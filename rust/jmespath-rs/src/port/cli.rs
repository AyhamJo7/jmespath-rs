//! `bin/jp.py`: argparse's parser for `expression [-f FILENAME] [--ast]`, then search or AST.

use std::io::{Read, Write};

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

struct Args {
    expression: Option<String>,
    filename: Option<String>,
    ast: bool,
}

enum Parsed {
    Args(Args),
    /// Help was printed or an error reported; exit with this code.
    Exit(i32),
}

const OPTIONS: [&str; 5] = ["-h", "--help", "-f", "--filename", "--ast"];

fn argparse_error(run: &mut Run, message: &str) -> Parsed {
    run.stderr.extend_from_slice(USAGE.as_bytes());
    run.stderr
        .extend_from_slice(format!("{PROG}: error: {message}\n").as_bytes());
    Parsed::Exit(2)
}

fn is_negative_number(arg: &str) -> bool {
    let rest = &arg[1..];
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    digits(rest)
        || rest
            .split_once('.')
            .is_some_and(|(a, b)| a.chars().all(|c| c.is_ascii_digit()) && digits(b))
}

/// An option's canonical string and the value attached to it (`--filename=x`, `-fx`).
type Matched = (&'static str, Option<String>);

/// What `classify` makes of an argument that is not an option or a positional: `Ok(())` for an
/// unknown option (kept in the extras as written), `Err` for an argparse error message.
type Unmatched = Result<(), String>;

/// The option an argument names, with an attached value, or `None` for a positional.
fn classify(arg: &str) -> Result<Option<Matched>, Unmatched> {
    if !arg.starts_with('-') || arg == "-" {
        return Ok(None);
    }
    if let Some(found) = OPTIONS.iter().find(|o| **o == arg) {
        return Ok(Some((found, None)));
    }
    if let Some((name, value)) = arg.split_once('=')
        && let Some(found) = OPTIONS.iter().find(|o| **o == name)
    {
        return Ok(Some((found, Some(value.to_string()))));
    }
    let mut matches: Vec<Matched> = Vec::new();
    if arg.starts_with("--") {
        let (prefix, value) = match arg.split_once('=') {
            Some((p, v)) => (p, Some(v.to_string())),
            None => (arg, None),
        };
        for o in OPTIONS.iter().filter(|o| o.starts_with("--")) {
            if o.starts_with(prefix) {
                matches.push((o, value.clone()));
            }
        }
    } else {
        let short = arg.chars().take(2).collect::<String>();
        let rest: String = arg.chars().skip(2).collect();
        for o in OPTIONS {
            if o == short {
                matches.push((o, Some(rest.clone())));
            } else if o.starts_with(arg) {
                matches.push((o, None));
            }
        }
    }
    match matches.len() {
        0 => {}
        1 => return Ok(matches.pop()),
        _ => {
            let names: Vec<&str> = matches.iter().map(|m| m.0).collect();
            let prefix = arg.split_once('=').map_or(arg, |(p, _)| p);
            return Err(Err(format!(
                "ambiguous option: {prefix} could match {}",
                names.join(", ")
            )));
        }
    }
    if is_negative_number(arg) || arg.contains(' ') {
        return Ok(None);
    }
    Err(Ok(()))
}

fn parse_args(argv: &[String], run: &mut Run) -> Parsed {
    let mut args = Args {
        expression: None,
        filename: None,
        ast: false,
    };
    let mut extras: Vec<String> = Vec::new();
    let mut only_positionals = false;
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        i += 1;
        if !only_positionals && arg == "--" {
            only_positionals = true;
            continue;
        }
        let kind = if only_positionals {
            Ok(None)
        } else {
            classify(arg)
        };
        match kind {
            Ok(None) => {
                if args.expression.is_none() {
                    args.expression = Some(arg.clone());
                } else {
                    extras.push(arg.clone());
                }
            }
            Err(Ok(())) => extras.push(arg.clone()),
            Err(Err(message)) => return argparse_error(run, &message),
            Ok(Some((option, explicit))) => match option {
                "-h" | "--help" => {
                    if let Some(v) = explicit.filter(|v| !v.is_empty() || arg.contains('=')) {
                        return argparse_error(
                            run,
                            &format!(
                                "argument -h/--help: ignored explicit argument {}",
                                str_repr(&v)
                            ),
                        );
                    }
                    run.stdout.extend_from_slice(HELP.as_bytes());
                    return Parsed::Exit(0);
                }
                "--ast" => {
                    if let Some(v) = explicit {
                        return argparse_error(
                            run,
                            &format!("argument --ast: ignored explicit argument {}", str_repr(&v)),
                        );
                    }
                    args.ast = true;
                }
                _ => {
                    let value = match explicit.filter(|v| !v.is_empty() || arg.contains('=')) {
                        Some(v) => v,
                        None => {
                            let next = argv.get(i);
                            let takes = next.is_some_and(|n| {
                                only_positionals
                                    || !n.starts_with('-')
                                    || n == "-"
                                    || is_negative_number(n)
                                    || n.contains(' ')
                            });
                            if !takes || next.is_some_and(|n| n == "--") {
                                return argparse_error(
                                    run,
                                    "argument -f/--filename: expected one argument",
                                );
                            }
                            i += 1;
                            argv[i - 1].clone()
                        }
                    };
                    args.filename = Some(value);
                }
            },
        }
    }
    if args.expression.is_none() {
        return argparse_error(run, "the following arguments are required: expression");
    }
    if !extras.is_empty() {
        return argparse_error(
            run,
            &format!("unrecognized arguments: {}", extras.join(" ")),
        );
    }
    Parsed::Args(args)
}

/// An uncaught exception: the traceback header, one frame, then `Class: message`.
fn traceback(run: &mut Run, e: &Error) {
    let mut text =
        String::from("Traceback (most recent call last):\n  File \"jp.py\", line 1, in <module>\n");
    text.push_str(&e.qualified());
    if !e.message.is_empty() {
        text.push_str(": ");
        text.push_str(&e.message);
    }
    text.push('\n');
    run.stderr.extend_from_slice(text.as_bytes());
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
fn read_file(name: &str) -> Result<String, Error> {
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
    let args = match parse_args(argv, &mut run) {
        Parsed::Args(a) => a,
        Parsed::Exit(code) => {
            run.code = code;
            return run;
        }
    };
    let expression = args.expression.unwrap_or_default();
    if args.ast {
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
    let data = match &args.filename {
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
