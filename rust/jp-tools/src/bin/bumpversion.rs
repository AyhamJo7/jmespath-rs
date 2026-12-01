//! `scripts/bumpversion`: set the version in `setup.py` and `jmespath/__init__.py`, show the diff,
//! and commit on a yes.
//!
//! The original finds the project from its own path; a compiled program has none, so this one
//! takes the git top level of the current directory (ADR-011).

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use jp_tools::argparse::{Action, Opt, Outcome, Spec};
use jp_tools::cli::traceback_named;
use jp_tools::git::{check_call, check_output};

const PROG: &str = "bumpversion";
const USAGE: &str = r#"bumpversion [-h] release_version"#;
const HELP: &str = r#"usage: bumpversion [-h] release_version

positional arguments:
  release_version

options:
  -h, --help       show this help message and exit
"#;

fn fail(class: &str, message: &str) -> ExitCode {
    let _ = std::io::stdout().flush();
    eprint!("{}", traceback_named(PROG, class, message));
    ExitCode::from(1)
}

/// `open_file(name)`'s path: the project root joined with `name`.
fn project_file(name: &str) -> Result<PathBuf, String> {
    let root = check_output("git rev-parse --show-toplevel")?;
    Ok(PathBuf::from(root.trim_end()).join(name))
}

/// Rewrite the lines that start with `prefix`, reading as Python's text mode does (`\r\n` and
/// `\r` become `\n`).
fn rewrite(name: &str, prefix: &str, line: &str) -> Result<(), (String, String)> {
    let path = project_file(name).map_err(|e| ("subprocess.CalledProcessError".to_string(), e))?;
    let shown = jmespath_rs::port::api::py_repr(&jmespath_rs::port::api::Value::Str(
        path.display().to_string(),
    ));
    let text = std::fs::read_to_string(&path).map_err(|_| {
        (
            "FileNotFoundError".to_string(),
            format!("[Errno 2] No such file or directory: {shown}"),
        )
    })?;
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let out: String = text
        .split_inclusive('\n')
        .map(|l| if l.starts_with(prefix) { line } else { l })
        .collect();
    std::fs::write(&path, out).map_err(|e| ("PermissionError".to_string(), e.to_string()))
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
    let version = args
        .value("release_version")
        .unwrap_or_default()
        .to_string();
    for (name, prefix, line) in [
        (
            "setup.py",
            "    version=",
            format!("    version='{version}',\n"),
        ),
        (
            "jmespath/__init__.py",
            "__version__ =",
            format!("__version__ = '{version}'\n"),
        ),
    ] {
        if let Err((class, message)) = rewrite(name, prefix, &line) {
            return fail(&class, &message);
        }
    }
    if let Err(e) = check_call("git diff") {
        return fail("subprocess.CalledProcessError", &e);
    }
    // `input("Accept changes? ")`: the prompt goes out flushed; end of input is an `EOFError`.
    print!("Accept changes? ");
    let _ = std::io::stdout().flush();
    let mut response = String::new();
    match std::io::stdin().lock().read_line(&mut response) {
        Ok(0) | Err(_) => return fail("EOFError", "EOF when reading a line"),
        Ok(_) => {}
    }
    if response.trim().to_lowercase().starts_with('y')
        && let Err(e) = check_call(&format!("git commit -a -m \"Bump version to {version}\""))
    {
        return fail("subprocess.CalledProcessError", &e);
    }
    ExitCode::SUCCESS
}
