//! `scripts/release`: release branch, version bump, merge to master, signed tag, merge back,
//! push. The bump runs the Rust `bumpversion` next to this program (ADR-011).

use std::fmt::Write as _;
use std::io::Write;
use std::process::{Command, ExitCode};

use jmespath_rs::port::api::{Value, py_repr};
use jp_tools::argparse::{Action, Opt, Outcome, Spec};
use jp_tools::cli::traceback_named;
use jp_tools::git::{called_process_error, check_call, check_output};

const PROG: &str = "release";
const USAGE: &str = r#"release [-h] release_version"#;
const HELP: &str = r#"usage: release [-h] release_version

positional arguments:
  release_version

options:
  -h, --help       show this help message and exit
"#;

/// What `print` wrote: Python buffers it when stdout is a pipe, so it comes out at exit, after
/// what the commands printed.
struct Printed(String);

impl Printed {
    fn run(&mut self, command: &str) -> Result<(), (String, String)> {
        let _ = writeln!(self.0, "Running: {command}");
        check_call(command).map_err(|e| ("subprocess.CalledProcessError".to_string(), e))
    }

    fn flush(&self) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(self.0.as_bytes());
        let _ = out.flush();
    }
}

fn called(e: String) -> (String, String) {
    ("subprocess.CalledProcessError".to_string(), e)
}

fn release(version: &str, printed: &mut Printed) -> Result<(), (String, String)> {
    let branch = check_output("git rev-parse --abbrev-ref HEAD").map_err(called)?;
    let branch = branch.trim();
    if branch != "develop" {
        return Err((
            "AssertionError".to_string(),
            format!(
                "Must be on the develop branch, not {}",
                py_repr(&Value::Str(branch.to_string()))
            ),
        ));
    }
    let status = check_output("git status --short").map_err(called)?;
    if !status.trim().is_empty() {
        return Err((
            "AssertionError".to_string(),
            format!("Can't have any pending changes:\n{}", status.trim()),
        ));
    }
    check_call(&format!("git checkout -b release-{version}")).map_err(called)?;
    let bump = std::env::current_exe()
        .map(|exe| exe.with_file_name("bumpversion"))
        .map_err(|e| called(e.to_string()))?;
    let status = Command::new(&bump)
        .arg(version)
        .status()
        .map_err(|e| called(e.to_string()))?;
    if !status.success() {
        return Err(called(called_process_error(
            &format!("scripts/bumpversion {version}"),
            status.code().unwrap_or(-1),
        )));
    }
    printed.run("git checkout master")?;
    printed.run(&format!("git merge --no-ff release-{version}"))?;
    printed.run(&format!(
        "git tag -s -m \"Tagging {version} release\" {version}"
    ))?;
    printed.run("git checkout develop")?;
    printed.run(&format!("git merge --no-ff release-{version}"))?;
    printed.run("git push origin develop")?;
    printed.run("git push origin master")?;
    printed.run("git push --tags")?;
    let _ = writeln!(
        printed.0,
        "Completed, run \"python setup.py sdist upload\" to upload changes to pypi."
    );
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let spec = Spec {
        prog: PROG,
        usage: USAGE.to_string(),
        help: HELP.to_string(),
        options: vec![Opt {
            strings: &["-h", "--help"],
            dest: "help",
            action: Action::Help,
        }],
        positionals: vec!["release_version"],
        check: None,
    };
    let args = match spec.parse(&argv) {
        Outcome::Parsed(m) => m,
        Outcome::Exit {
            stdout,
            stderr,
            code,
        } => {
            print!("{stdout}");
            eprint!("{stderr}");
            return ExitCode::from(u8::try_from(code).unwrap_or(1));
        }
    };
    let mut printed = Printed(String::new());
    let result = release(
        args.value("release_version").unwrap_or_default(),
        &mut printed,
    );
    printed.flush();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err((class, message)) => {
            eprint!("{}", traceback_named(PROG, &class, &message));
            ExitCode::from(1)
        }
    }
}
