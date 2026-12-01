//! `perf/perftest.py`: time lexing, parsing and searching the benchmark expressions.

use std::io::Write;
use std::process::ExitCode;
use std::time::Instant;

use jmespath_rs::port::api::{Error, ErrorKind, Parser, Value, loads, py_str, subscript, tokenize};
use jmespath_rs::port::value::py_eq;
use jp_tools::argparse::{Action, Opt, Outcome, Spec};
use jp_tools::cli::{read_file, traceback_text};

const PROG: &str = "perftest.py";
const USAGE: &str = "perftest.py [-h] [-f FILENAME]";
const HELP: &str = "usage: perftest.py [-h] [-f FILENAME]

options:
  -h, --help            show this help message and exit
  -f FILENAME, --filename FILENAME
";
/// `APPROX_RUN_TIME`: each measurement repeats until this many seconds have passed.
const APPROX_RUN_TIME: f64 = 0.5;

/// `BENCHMARK_FILE`: `tests/compliance/benchmarks.json` of the checkout this was built from.
fn benchmark_file() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/compliance/benchmarks.json"
    )
    .to_string()
}

struct Case {
    given: Value,
    name: Value,
    expression: String,
    result: Value,
    full: bool,
}

/// Repeats `f` until `APPROX_RUN_TIME` has passed and returns the mean time of one call.
fn mean_time(mut f: impl FnMut() -> Result<(), Error>) -> Result<f64, Error> {
    let mut duration = 0.0;
    let mut i = 0u64;
    loop {
        i += 1;
        let start = Instant::now();
        f()?;
        duration += start.elapsed().as_secs_f64();
        if duration >= APPROX_RUN_TIME {
            return Ok(duration / i as f64);
        }
    }
}

fn run_tests(cases: &[Case], out: &mut impl Write) -> Result<(), Error> {
    for case in cases {
        let lex_time = mean_time(|| tokenize(&case.expression).map(drop))?;
        let parse_time = mean_time(|| {
            Parser::purge();
            Parser::new().parse(&case.expression).map(drop)
        })?;
        let (search_time, combined_time) = if case.full {
            let parsed = Parser::new().parse(&case.expression)?;
            let search_time = mean_time(|| parsed.search(&case.given, None).map(drop))?;
            let combined_time = mean_time(|| {
                Parser::purge();
                let r = Parser::new()
                    .parse(&case.expression)?
                    .search(&case.given, None)?;
                if !py_eq(&r, &case.result) {
                    return Err(Error::new(
                        ErrorKind::RuntimeError,
                        format!(
                            "Unexpected result, received: {}, expected: {}",
                            py_str(&r),
                            py_str(&case.result)
                        ),
                    ));
                }
                Ok(())
            })?;
            (search_time, combined_time)
        } else {
            (0.0, 0.0)
        };
        let _ = write!(
            out,
            "lex_time: {:10.5}us, parse_time: {:10.5}us, search_time: {:10.5}us combined_time: {:10.5}us ",
            1_000_000.0 * lex_time,
            1_000_000.0 * parse_time,
            1_000_000.0 * search_time,
            1_000_000.0 * combined_time
        );
        let _ = writeln!(out, "name: {}", py_str(&case.name));
        let _ = out.flush();
    }
    Ok(())
}

fn add_cases(data: &Value, loaded: &mut Vec<Case>) -> Result<(), Error> {
    // `for case in data['cases']`: a dict gives its keys, a string its characters.
    let cases: Vec<Value> = match subscript(data, "cases")? {
        Value::List(items) => items.to_vec(),
        Value::Dict(d) => d.keys().map(|k| Value::Str(k.clone())).collect(),
        Value::Str(s) => jmespath_rs::port::surrogate::points(s)
            .map(|cp| Value::Str(jmespath_rs::port::surrogate::encode(&[cp])))
            .collect(),
        other => {
            return Err(Error::type_error(format!(
                "'{}' object is not iterable",
                other.type_name()
            )));
        }
    };
    for case in &cases {
        let given = subscript(data, "given")?.clone();
        let expression = subscript(case, "expression")?.clone();
        let name = match case {
            Value::Dict(d) => d.get("comment").cloned().unwrap_or(expression.clone()),
            _ => expression.clone(),
        };
        let result = match case {
            Value::Dict(d) => d.get("result").cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
        let bench = subscript(case, "bench")?;
        loaded.push(Case {
            given,
            name,
            expression: py_str(&expression),
            result,
            full: matches!(bench, Value::Str(s) if s == "full"),
        });
    }
    Ok(())
}

fn load_tests(filename: &str) -> Result<Vec<Case>, Error> {
    let data = loads(&jmespath_rs::port::surrogate::escape(&read_file(filename)?))?;
    let mut loaded = Vec::new();
    match &data {
        Value::List(items) => {
            for d in items.iter() {
                add_cases(d, &mut loaded)?;
            }
        }
        other => add_cases(other, &mut loaded)?,
    }
    Ok(loaded)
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
                strings: &["-f", "--filename"],
                dest: "filename",
                action: Action::Value,
            },
        ],
        positionals: vec![],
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
    let filename = args
        .value("filename")
        .map_or_else(benchmark_file, str::to_string);
    let mut out = std::io::stdout().lock();
    match load_tests(&filename).and_then(|cases| run_tests(&cases, &mut out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = out.flush();
            eprint!("{}", traceback_text(PROG, &e));
            ExitCode::from(1)
        }
    }
}
