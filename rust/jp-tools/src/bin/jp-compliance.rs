//! `bin/jp-compliance`: run the JMESPath compliance tests against a `jp` executable.
//!
//! The original crashes on Python 3 as soon as it runs a test: it writes a `str` to the child's
//! binary stdin. This port runs the tests as the script means to (ADR-007 in rust/DECISIONS.md).

use std::io::{Read, Write};
use std::process::{Command, ExitCode, Stdio};

use jmespath_rs::port::api::{Error, Value, dumps_default, loads, py_str};
use jmespath_rs::port::value::py_eq;
use jp_tools::argparse::{Action, Opt, Outcome, Spec};
use jp_tools::cli::{read_file, traceback_text};

const PROG: &str = "jp-compliance";
/// The module docstring, which the original gives argparse as its usage.
const USAGE: &str = r##"JMESPath compliance test runner.

This is a test runner that will run the JMESPath compliance tests against a
JMESPath executable.

Compliance tests are broken down into three components:

    * The filename that contains the test.  These are grouped by feature.  The
    * test group within the file. A test group can have multiple tests.  The
    * test case number.  This is an individual test.

If "-t/--tests" is not provided then all compliance tests are run.
You can specify which tests to run using the "-t/--tests" argument.
Each test is specified as a comma separated list consisting of
"category,group_number,test_number".  The group number and test number
are optional.  If no test number if provided all tests within the group
are run.  If no group number is given, all tests in that category
are run.  To see a list of categories use the "-l/--list" option.
Multiple comma separates values are space separated.

When a test failure occurs, the category, group number, and test number are
displayed in the failure message.  This allows you to quickly rerun a specific
test.

Examples
========

These examples show how to run the compliance tests against the "jp"
executable.

Run all the basic tests::

    jp-compliance -e jp -t basic

Run all the basic tests in group 1::

    jp-compliance -e jp -t basic,1

Run the filter and function tests::

    jp-compliance -e jp -t filters functions

Run the filter and function tests in group 1::

    jp-compliance -e jp -t filters,1 functions,1"##;
const HELP: &str = r##"usage: JMESPath compliance test runner.

This is a test runner that will run the JMESPath compliance tests against a
JMESPath executable.

Compliance tests are broken down into three components:

    * The filename that contains the test.  These are grouped by feature.  The
    * test group within the file. A test group can have multiple tests.  The
    * test case number.  This is an individual test.

If "-t/--tests" is not provided then all compliance tests are run.
You can specify which tests to run using the "-t/--tests" argument.
Each test is specified as a comma separated list consisting of
"category,group_number,test_number".  The group number and test number
are optional.  If no test number if provided all tests within the group
are run.  If no group number is given, all tests in that category
are run.  To see a list of categories use the "-l/--list" option.
Multiple comma separates values are space separated.

When a test failure occurs, the category, group number, and test number are
displayed in the failure message.  This allows you to quickly rerun a specific
test.

Examples
========

These examples show how to run the compliance tests against the "jp"
executable.

Run all the basic tests::

    jp-compliance -e jp -t basic

Run all the basic tests in group 1::

    jp-compliance -e jp -t basic,1

Run the filter and function tests::

    jp-compliance -e jp -t filters functions

Run the filter and function tests in group 1::

    jp-compliance -e jp -t filters,1 functions,1

options:
  -h, --help            show this help message and exit
  -e EXE, --exe EXE     The JMESPath executable to use.
  -t TESTS [TESTS ...], --tests TESTS [TESTS ...]
                        The compliance tests to run. If this value is not
                        provided, then all compliance tests are run.
  -l, --list            List the available compliance tests to run. These
                        values can then be used with the "-t/--tests"
                        argument. If this argument is specified, no tests will
                        actually be run.
"##;

/// `TEST_DIR`: `tests/compliance` of the checkout this was built from.
fn test_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/compliance"
    ))
}

/// `test_spec(value)`: `category[,group[,test]]`, the numbers as `int()` reads them.
fn test_spec(value: &str) -> Option<Vec<(&'static str, Value)>> {
    let parts: Vec<&str> = value.split(',').collect();
    let mut spec = vec![("category", Value::Str(parts[0].to_string()))];
    let int = |s: &str| jmespath_rs::port::api::py_int(s).map(Value::Int);
    match parts.len() {
        2 => spec.push(("group_number", int(parts[1])?)),
        3 => {
            spec.push(("group_number", int(parts[1])?));
            spec.push(("test_number", int(parts[2])?));
        }
        _ => {}
    }
    Some(spec)
}

fn check(dest: &str, value: &str) -> Option<String> {
    (dest == "tests" && test_spec(value).is_none()).then(|| {
        format!(
            "invalid test_spec value: {}",
            jmespath_rs::port::api::py_repr(&Value::Str(value.to_string()))
        )
    })
}

/// `os.walk(TEST_DIR)`'s `.json` files: each folder's files in the order the directory lists
/// them, then its subfolders.
fn compliance_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if path.to_string_lossy().ends_with(".json") {
            out.push(path);
        }
    }
    for sub in subdirs {
        compliance_files(&sub, out);
    }
}

fn value_error(message: &str) -> Error {
    Error::new(jmespath_rs::port::api::ErrorKind::ValueError, message)
}

/// `shlex.split(s)` (POSIX rules, no comments).
fn shlex_split(s: &str) -> Result<Vec<String>, Error> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(x) => word.push(x),
                        None => return Err(value_error("No closing quotation")),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(x @ ('\\' | '"' | '$' | '`' | '\n')) => word.push(x),
                            Some(x) => {
                                word.push('\\');
                                word.push(x);
                            }
                            None => return Err(value_error("No closing quotation")),
                        },
                        Some(x) => word.push(x),
                        None => return Err(value_error("No closing quotation")),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some(x) => word.push(x),
                    None => return Err(value_error("No escaped character")),
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

fn field(case: &jmespath_rs::port::api::Dict, key: &str) -> Result<Value, Error> {
    case.get(key).cloned().ok_or_else(|| {
        Error::new(
            jmespath_rs::port::api::ErrorKind::KeyError,
            jmespath_rs::port::api::py_repr(&Value::Str(key.to_string())),
        )
    })
}

/// `subprocess.Popen(command, ...)`, the given data on stdin, then `communicate()`.
fn run_jp(command: &[String], input: &str) -> Result<(String, String), Error> {
    let not_found = |e: &std::io::Error| {
        Error::new(
            jmespath_rs::port::api::ErrorKind::FileNotFoundError,
            format!(
                "[Errno {}] No such file or directory: {}",
                e.raw_os_error().unwrap_or(2),
                jmespath_rs::port::api::py_repr(&Value::Str(command[0].clone()))
            ),
        )
    };
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| not_found(&e))?;
    let mut stdin = child.stdin.take();
    let input = input.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        if let Some(stdin) = stdin.as_mut() {
            let _ = stdin.write_all(&input);
        }
    });
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_end(&mut stdout);
    }
    if let Some(mut err) = child.stderr.take() {
        let _ = err.read_to_end(&mut stderr);
    }
    let _ = writer.join();
    let _ = child.wait();
    Ok((
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    ))
}

fn run_tests(
    exe: Option<&str>,
    tests: Option<&[Vec<(&'static str, Value)>]>,
    out: &mut impl Write,
) -> Result<(), Error> {
    let mut files = Vec::new();
    compliance_files(&test_dir(), &mut files);
    for file in files {
        let category = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let groups = loads(&jmespath_rs::port::surrogate::escape(&read_file(
            &file.to_string_lossy(),
        )?))?;
        let Value::List(groups) = groups else {
            continue;
        };
        for (group_number, group) in groups.iter().enumerate() {
            let Value::Dict(group) = group else { continue };
            let given = field(group, "given")?;
            let Value::List(cases) = field(group, "cases")? else {
                continue;
            };
            for (test_number, case) in cases.iter().enumerate() {
                let mut current = jmespath_rs::port::api::Dict::new();
                current.insert("given".into(), given.clone());
                current.insert("group_number".into(), Value::int(group_number as i64));
                current.insert("test_number".into(), Value::int(test_number as i64));
                current.insert("category".into(), Value::Str(category.clone()));
                if let Value::Dict(case) = case {
                    for (k, v) in case.iter() {
                        current.insert(k.clone(), v.clone());
                    }
                }
                let should_run = match tests {
                    None => true,
                    Some(specs) => specs.iter().any(|spec| {
                        spec.iter()
                            .all(|(k, v)| current.get(*k).is_some_and(|c| py_eq(v, c)))
                    }),
                };
                if should_run {
                    run_test(exe, &current, out)?;
                }
            }
        }
    }
    Ok(())
}

fn run_test(
    exe: Option<&str>,
    case: &jmespath_rs::port::api::Dict,
    out: &mut impl Write,
) -> Result<(), Error> {
    let Some(exe) = exe else {
        return Err(value_error("s argument must not be None"));
    };
    let mut command = shlex_split(exe)?;
    command.push(py_str(&field(case, "expression")?));
    let input = dumps_default(&field(case, "given")?)?;
    let (stdout, stderr) = run_jp(&command, &input)?;
    let text = |key: &str| case.get(key).map(py_str).unwrap_or_default();
    let head = format!(
        "\nFAIL {},{},{}\nThe expression: {}\n",
        text("category"),
        text("group_number"),
        text("test_number"),
        text("expression")
    );
    if let Some(expected) = case.get("result") {
        let actual = loads(&jmespath_rs::port::surrogate::escape(&stdout))?;
        if py_eq(&actual, expected) {
            let _ = out.write_all(b".");
        } else {
            let _ = write!(
                out,
                "{head}was suppose to give: {}\nbut instead gave: {}\n",
                dumps_default(expected)?,
                dumps_default(&actual)?
            );
        }
    } else {
        let error = py_str(&field(case, "error")?);
        if stderr.contains(&error) {
            let _ = out.write_all(b".");
        } else {
            let _ = write!(
                out,
                "{head}was suppose to emit the error: {error}\nbut instead gave: \n{stderr}\n"
            );
        }
    }
    let _ = out.flush();
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<String> = jp_tools::cli::args();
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
                strings: &["-e", "--exe"],
                dest: "exe",
                action: Action::Value,
            },
            Opt {
                strings: &["-t", "--tests"],
                dest: "tests",
                action: Action::Values,
            },
            Opt {
                strings: &["-l", "--list"],
                dest: "list",
                action: Action::Flag,
            },
        ],
        positionals: vec![],
        check: Some(check),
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
    let mut out = std::io::stdout().lock();
    if args.flag("list") {
        let mut files = Vec::new();
        compliance_files(&test_dir(), &mut files);
        let _ = out.write_all(b"Available test types:\n\n");
        for file in files {
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let _ = writeln!(out, "{stem}");
        }
    } else {
        let tests: Option<Vec<Vec<(&'static str, Value)>>> = args
            .values("tests")
            .map(|values| values.iter().filter_map(|v| test_spec(v)).collect());
        if let Err(e) = run_tests(args.value("exe"), tests.as_deref(), &mut out) {
            let _ = out.flush();
            eprint!("{}", traceback_text(PROG, &e));
            return ExitCode::from(1);
        }
    }
    let _ = out.write_all(b"\n");
    ExitCode::SUCCESS
}
