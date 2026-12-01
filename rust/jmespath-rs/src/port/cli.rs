//! `bin/jp.py`: argparse's parser for `expression [-f FILENAME] [--ast]`, then search or AST.

use std::io::{Read, Write};

use super::argparse::{Action, Opt, Outcome, Spec};
use super::errors::{Error, Kind};
use super::fmt::str_repr;
use super::{json, pprint};

const PROG: &str = "jp.py";
const USAGE: &str = "usage: jp.py [-h] [-f FILENAME] [--ast] expression\n";
const HELP: &str = "usage: jp.py [-h] [-f FILENAME] [--ast] expression

positional arguments:
  expression

options:
  -h, --help            show this help message and exit
  -f FILENAME, --filename FILENAME
                        The filename containing the input data. If a filename
                        is not given then data is read from stdin.
  --ast                 Pretty print the AST, do not search the data.
";

/// What one run printed and its exit code.
pub struct Run {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub code: i32,
}

impl Run {
    fn new() -> Self {
        Self {
            stdout: Vec::new(),
            stderr: Vec::new(),
            code: 0,
        }
    }
}

fn spec() -> Spec {
    Spec {
        prog: PROG,
        usage: USAGE.trim_start_matches("usage: ").trim_end().to_string(),
        help: HELP.to_string(),
        options: vec![
            Opt {
                strings: &["-h", "--help"],
                dest: "help",
                action: Action::Help,
            },
            Opt {
                strings: &["-f", "--filename"],
                dest: "filename",
                action: Action::Value,
            },
            Opt {
                strings: &["--ast"],
                dest: "ast",
                action: Action::Flag,
            },
        ],
        positionals: vec!["expression"],
        check: None,
    }
}

/// An uncaught exception: the traceback header, one frame, then `Class: message`.
/// What Python prints for an uncaught exception: the traceback header, one frame of `script`,
/// then `Class: message`. The recordings read the frames as a wildcard.
pub fn traceback_text(script: &str, e: &Error) -> String {
    let mut text =
        format!("Traceback (most recent call last):\n  File \"{script}\", line 1, in <module>\n");
    text.push_str(&e.qualified());
    if !e.message.is_empty() {
        text.push_str(": ");
        text.push_str(&e.message);
    }
    text.push('\n');
    text
}

fn traceback(run: &mut Run, e: &Error) {
    run.stderr
        .extend_from_slice(traceback_text(PROG, e).as_bytes());
    run.code = 1;
}

fn utf8_error(bytes: &[u8], e: &std::str::Utf8Error) -> Error {
    let pos = e.valid_up_to();
    let byte = bytes[pos];
    let reason = match e.error_len() {
        None => "unexpected end of data",
        Some(_) if (0x80..0xc2).contains(&byte) || byte > 0xf4 => "invalid start byte",
        Some(_) => "invalid continuation byte",
    };
    Error::new(
        Kind::UnicodeDecodeError,
        format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {pos}: {reason}"),
    )
}

fn decode(bytes: &[u8]) -> Result<String, Error> {
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|e| utf8_error(bytes, &e))
}

/// `open(filename, 'r').read()`: text mode turns `\r\n` and `\r` into `\n`.
pub fn read_file(name: &str) -> Result<String, Error> {
    let os_error = |e: &std::io::Error| {
        let (kind, errno, text) = match e.kind() {
            std::io::ErrorKind::NotFound => {
                (Kind::FileNotFoundError, 2, "No such file or directory")
            }
            std::io::ErrorKind::PermissionDenied => {
                (Kind::PermissionError, 13, "Permission denied")
            }
            std::io::ErrorKind::IsADirectory => (Kind::IsADirectoryError, 21, "Is a directory"),
            _ => (
                Kind::FileNotFoundError,
                e.raw_os_error().unwrap_or(0),
                "OS error",
            ),
        };
        Error::new(kind, format!("[Errno {errno}] {text}: {}", str_repr(name)))
    };
    let bytes = std::fs::read(name).map_err(|e| os_error(&e))?;
    let text = decode(&bytes)?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Run `jp.py` with these arguments (without the program name) and this standard input.
pub fn run(argv: &[String], stdin: &mut dyn Read) -> Run {
    let mut run = Run::new();
    let args = match spec().parse(argv) {
        Outcome::Parsed(m) => m,
        Outcome::Exit {
            stdout,
            stderr,
            code,
        } => {
            run.stdout = stdout.into_bytes();
            run.stderr = stderr.into_bytes();
            run.code = code;
            return run;
        }
    };
    let expression = args.value("expression").unwrap_or_default().to_string();
    if args.flag("ast") {
        match super::parser::parse(&expression) {
            Ok(node) => {
                let text = pprint::pformat(&node.to_value());
                run.stdout.extend_from_slice(text.as_bytes());
                run.stdout.push(b'\n');
            }
            Err(e) => traceback(&mut run, &e),
        }
        return run;
    }
    let data = match args.value("filename") {
        Some(name) => read_file(name),
        None => {
            let mut bytes = Vec::new();
            let _ = stdin.read_to_end(&mut bytes);
            decode(&bytes)
        }
    };
    let data = match data.and_then(|text| json::loads(&text)) {
        Ok(d) => d,
        Err(e) => {
            traceback(&mut run, &e);
            return run;
        }
    };
    let result = super::api::search_value(&expression, &data).and_then(|v| json::dumps_pretty(&v));
    match result {
        Ok(text) => {
            run.stdout.extend_from_slice(text.as_bytes());
            run.stdout.push(b'\n');
        }
        Err(e) => {
            let label = if e.is_arity_error() {
                Some("invalid-arity")
            } else if e.kind == Kind::JMESPathTypeError {
                Some("invalid-type")
            } else if e.kind == Kind::UnknownFunctionError {
                Some("unknown-function")
            } else if e.is_parse_error() {
                Some("syntax-error")
            } else {
                None
            };
            match label {
                Some(label) => {
                    run.stderr
                        .extend_from_slice(format!("{label}: {}\n", e.message).as_bytes());
                    run.code = 1;
                }
                None => traceback(&mut run, &e),
            }
        }
    }
    run
}

/// `jp.py` as a process: arguments from the command line, standard input, exit code.
pub fn main() -> i32 {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let out = run(&argv, &mut std::io::stdin().lock());
    let _ = std::io::stdout().write_all(&out.stdout);
    let _ = std::io::stderr().write_all(&out.stderr);
    out.code
}
