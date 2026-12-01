//! `bin/jp.py`: argparse's parser for `expression [-f FILENAME] [--ast]`, then search or AST.

use std::io::{Read, Write};

use crate::argparse::{Action, Opt, Outcome, Spec};
use crate::pprint;
use jmespath_rs::port::surrogate;

/// `sys.argv[1:]`: decoded as Python does, bytes that are not UTF-8 becoming lone surrogates.
pub fn args() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|a| {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStrExt;
                surrogate::decode_escape(a.as_bytes())
            }
            #[cfg(not(unix))]
            {
                a.to_string_lossy().into_owned()
            }
        })
        .collect()
}
use jmespath_rs::port::api::{
    Error, ErrorKind as Kind, Value, compile, dumps, loads, py_repr, search_value,
};

fn str_repr(text: &str) -> String {
    py_repr(&Value::Str(text.to_string()))
}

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
    traceback_named(script, &e.qualified(), &e.message)
}

/// The same for an exception the library has no kind for (`AssertionError`,
/// `subprocess.CalledProcessError`), given by the name a traceback prints.
pub fn traceback_named(script: &str, class: &str, message: &str) -> String {
    let mut text =
        format!("Traceback (most recent call last):\n  File \"{script}\", line 1, in <module>\n");
    text.push_str(class);
    if !message.is_empty() {
        text.push_str(": ");
        text.push_str(message);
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

/// `bytes.decode("utf-8")`, strict, with CPython's `UnicodeDecodeError` text.
pub fn decode(bytes: &[u8]) -> Result<String, Error> {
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
    #[cfg(unix)]
    let path: std::path::PathBuf = {
        use std::os::unix::ffi::OsStringExt;
        let bytes = surrogate::encode_escape(name).ok_or_else(|| {
            Error::new(
                Kind::UnicodeEncodeError,
                surrogate::to_utf8(name).err().unwrap_or_default(),
            )
        })?;
        std::ffi::OsString::from_vec(bytes).into()
    };
    #[cfg(not(unix))]
    let path = std::path::PathBuf::from(name);
    let bytes = std::fs::read(path).map_err(|e| os_error(&e))?;
    let text = decode(&bytes)?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Run `jp.py` with these arguments (without the program name) and this standard input.
/// Python's stderr writes a lone surrogate as `\udxxx` (`backslashreplace`).
pub fn run(argv: &[String], stdin: &mut dyn Read) -> Run {
    let mut out = run_inner(argv, stdin);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    out.stderr = surrogate::backslash_replace(&stderr).into_bytes();
    out
}

/// `sys.stdout.write(text)`: a strict UTF-8 stream, so a lone surrogate raises
/// `UnicodeEncodeError` and nothing of `text` is written.
fn write_stdout(run: &mut Run, text: &str) -> bool {
    match surrogate::to_utf8(text) {
        Ok(plain) => {
            run.stdout.extend_from_slice(plain.as_bytes());
            true
        }
        Err(message) => {
            traceback(run, &Error::new(Kind::UnicodeEncodeError, message));
            false
        }
    }
}

fn run_inner(argv: &[String], stdin: &mut dyn Read) -> Run {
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
        match compile(&expression) {
            Ok(node) => {
                let text = pprint::pformat(&node.parsed_value());
                if write_stdout(&mut run, &text) {
                    run.stdout.push(b'\n');
                }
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
    // Text read from outside is plain UTF-8: escape U+10FFFF into Python text.
    let data = match data.and_then(|text| loads(&surrogate::escape(&text))) {
        Ok(d) => d,
        Err(e) => {
            traceback(&mut run, &e);
            return run;
        }
    };
    let result = search_value(&expression, &data).and_then(|v| dumps(&v));
    match result {
        Ok(text) => {
            if write_stdout(&mut run, &text) {
                run.stdout.push(b'\n');
            }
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
    let argv = args();
    let out = run(&argv, &mut std::io::stdin().lock());
    let _ = std::io::stdout().write_all(&out.stdout);
    let _ = std::io::stderr().write_all(&out.stderr);
    out.code
}
