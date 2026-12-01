//! `scripts/astrender`: draw an expression's AST with Graphviz and open the picture.
//!
//! The original checks for `dot` with `call(['type', 'dot'])`, which needs a `type` program; on
//! Linux `type` is only a shell builtin, so it fails there before doing anything. This port looks
//! for `dot` on `PATH`, as the check means to (ADR-009).

use std::process::{Command, ExitCode};

use jmespath_rs::port::api::{Error, ErrorKind, compile};
use jmespath_rs::port::argparse::{Action, Opt, Outcome, Spec};
use jmespath_rs::port::cli::traceback_text;

const PROG: &str = "astrender";
const USAGE: &str = r#"astrender [-h] [-s SAVE_FILE] expression"#;
const HELP: &str = r#"usage: astrender [-h] [-s SAVE_FILE] expression

positional arguments:
  expression            JMESPath expression.

options:
  -h, --help            show this help message and exit
  -s SAVE_FILE, --save-file SAVE_FILE
                        The filename to save the rendered AST. If no value is
                        specified, a temporary file will be used and
                        immediately deleted after displaying the AST.
"#;

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// `webbrowser.open(url)`: the desktop's opener; nothing happens when there is none.
fn open_in_browser(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = Command::new(opener).arg(url).status();
}

fn fail(e: &Error) -> ExitCode {
    eprint!("{}", traceback_text(PROG, e));
    ExitCode::from(1)
}

fn main() -> ExitCode {
    if !on_path("dot") {
        eprint!("Could not find the 'dot' executable.  Ensure that graphviz is installed.");
        return fail(&Error::new(
            ErrorKind::RuntimeError,
            "Could not find 'dot'.",
        ));
    }
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let spec = Spec {
        prog: PROG,
        usage: USAGE.to_string(),
        help: HELP.to_string(),
        options: vec![
            Opt {
                strings: &["-h", "--help"],
                dest: "help",
                action: Action::Help,
            },
            Opt {
                strings: &["-s", "--save-file"],
                dest: "save_file",
                action: Action::Value,
            },
        ],
        positionals: vec!["expression"],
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
    let parsed = match compile(args.value("expression").unwrap_or_default()) {
        Ok(p) => p,
        Err(e) if !matches!(e.kind, ErrorKind::TypeError | ErrorKind::OverflowError) => {
            eprintln!("Invalid expressions: {}", e.message);
            return ExitCode::from(1);
        }
        Err(e) => return fail(&e),
    };
    let contents = match parsed.render_dot_file() {
        Ok(c) => c,
        Err(e) => return fail(&e),
    };
    let dir = std::env::temp_dir();
    let stem = format!("tmp{}", std::process::id());
    let dot_file = dir.join(&stem);
    let png = dir.join(format!("{stem}.png"));
    if let Err(e) = std::fs::write(&dot_file, contents) {
        return fail(&Error::new(ErrorKind::PermissionError, e.to_string()));
    }
    let status = Command::new("dot")
        .arg("-Tpng")
        .arg(&dot_file)
        .arg("-o")
        .arg(&png)
        .status();
    let _ = std::fs::remove_file(&dot_file);
    if !status.is_ok_and(|s| s.success()) {
        return fail(&Error::new(
            ErrorKind::RuntimeError,
            format!(
                "Command 'dot -Tpng {} -o {}' failed",
                dot_file.display(),
                png.display()
            ),
        ));
    }
    open_in_browser(&format!("file://{}", png.display()));
    // As the original: no prompt, wait for an application to show the picture.
    std::thread::sleep(std::time::Duration::from_secs(2));
    if let Some(save) = args.value("save_file")
        && let Err(e) = std::fs::copy(&png, save)
    {
        return fail(&Error::new(ErrorKind::FileNotFoundError, e.to_string()));
    }
    let _ = std::fs::remove_file(&png);
    ExitCode::SUCCESS
}
