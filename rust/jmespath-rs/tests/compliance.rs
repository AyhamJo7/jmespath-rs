//! `tests/test_compliance.py`, ported: every case of `tests/compliance/*.json` and
//! `tests/legacy/*.json`. A `result` case must give that value (Python `==`); an `error` case must
//! raise a `ValueError` (every JMESPath error is one), not another exception.

use std::path::PathBuf;

use jmespath_rs::port::api::{ErrorKind, Value, compile, loads};
use jmespath_rs::port::value::py_eq;

fn files() -> Vec<PathBuf> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in ["tests/compliance", "tests/legacy"] {
        let mut found: Vec<PathBuf> = std::fs::read_dir(repo.join(dir))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        found.sort();
        out.extend(found);
    }
    out
}

fn is_value_error(kind: ErrorKind) -> bool {
    !matches!(
        kind,
        ErrorKind::TypeError
            | ErrorKind::AttributeError
            | ErrorKind::OverflowError
            | ErrorKind::FileNotFoundError
            | ErrorKind::IsADirectoryError
            | ErrorKind::PermissionError
    )
}

fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(d) => d.get(key),
        _ => None,
    }
}

#[test]
fn every_compliance_case() {
    let mut results = 0;
    let mut errors = 0;
    let mut failures = Vec::new();
    for path in files() {
        let text = std::fs::read_to_string(&path).unwrap();
        let Value::List(suites) = loads(&text).unwrap() else {
            panic!("{}: not a list", path.display())
        };
        for suite in suites.iter() {
            let given = field(suite, "given").cloned().unwrap_or(Value::Null);
            let Some(Value::List(cases)) = field(suite, "cases") else {
                continue;
            };
            for case in cases.iter() {
                let Some(Value::Str(expression)) = field(case, "expression") else {
                    continue;
                };
                let name = format!("{}: {expression}", path.display());
                if let Some(expected) = field(case, "result") {
                    results += 1;
                    match compile(expression).and_then(|p| p.search(&given, None)) {
                        Ok(actual) if py_eq(&actual, expected) => {}
                        Ok(actual) => failures.push(format!("{name}: got {actual:?}")),
                        Err(e) => failures.push(format!("{name}: {}: {}", e.class(), e.message)),
                    }
                } else if field(case, "error").is_some() {
                    errors += 1;
                    match compile(expression).and_then(|p| p.search(&given, None)) {
                        Err(e) if is_value_error(e.kind) => {}
                        Err(e) => failures.push(format!("{name}: raised {}", e.class())),
                        Ok(actual) => failures.push(format!("{name}: no error, got {actual:?}")),
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // The suite as shipped: 760 results and 151 errors (bench cases are not run).
    assert_eq!((results, errors), (760, 151));
}
