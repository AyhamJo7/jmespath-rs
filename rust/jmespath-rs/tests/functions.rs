//! `tests/test_functions.py`, `tests/test_search.py` and `tests/test_custom_functions.py`, ported.
//!
//! `test_can_max_datetimes` and `test_can_handle_decimals_as_numeric_type` hand the interpreter
//! Python `datetime` and `Decimal` objects: here they are `Value::Foreign` stand-ins that answer
//! what those objects answer. `test_can_handle_long_ints`, skipped on Python 3, is ported with an
//! int beyond i64.

use std::cmp::Ordering;
use std::rc::Rc;

use jmespath_rs::port::api::{Error, ErrorKind, Functions, Options, Value, loads, search};
use jmespath_rs::port::value::{Foreign, cmp_int_float, py_eq};
use num_bigint::BigInt;

fn j(text: &str) -> Value {
    loads(text).unwrap()
}

fn error_of(expression: &str, data: &str) -> (ErrorKind, String) {
    let e = search(expression, &j(data), None).unwrap_err();
    (e.kind, e.message)
}

// TestFunctions

#[test]
fn type_error_messages() {
    let (kind, message) = error_of("length(@)", "2");
    assert_eq!(kind, ErrorKind::JMESPathTypeError);
    assert!(message.contains("length()"), "{message}");
    assert!(message.contains("invalid type for value: 2"), "{message}");
    assert!(
        message.contains("expected one of: ['string', 'array', 'object']"),
        "{message}"
    );
    assert!(message.contains("received: \"number\""), "{message}");
}

#[test]
fn singular_in_error_message() {
    assert_eq!(
        error_of("length(@, @)", "[0, 1]"),
        (
            ErrorKind::ArityError,
            "Expected 1 argument for function length(), received 2".to_string()
        )
    );
}

#[test]
fn error_message_is_pluralized() {
    assert_eq!(
        error_of("sort_by(@)", "[0, 1]"),
        (
            ErrorKind::ArityError,
            "Expected 2 arguments for function sort_by(), received 1".to_string()
        )
    );
}

#[test]
fn variadic_is_pluralized() {
    assert_eq!(
        error_of("not_null()", "\"foo\""),
        (
            ErrorKind::VariadictArityError,
            "Expected at least 1 argument for function not_null(), received 0".to_string()
        )
    );
}

// TestSearchOptions

#[test]
fn can_provide_dict_cls() {
    let result = search(
        "{a: a, b: b, c: c}.*",
        &j(r#"{"c": "c", "b": "b", "a": "a", "d": "d"}"#),
        Some(&Options::default()),
    )
    .unwrap();
    assert!(py_eq(&result, &j(r#"["a", "b", "c"]"#)), "{result:?}");
}

fn number_pair(
    name: &'static str,
    apply: fn(f64, f64) -> f64,
) -> (&'static str, jmespath_rs::port::api::Function) {
    let f: jmespath_rs::port::api::Function = Box::new(move |args, _| {
        let num = |v: &Value| match v {
            Value::Int(i) => i.to_string().parse::<f64>().unwrap_or(f64::NAN),
            Value::Float(f) => *f,
            _ => f64::NAN,
        };
        let r = apply(num(&args[0]), num(&args[1]));
        Ok(if r.fract() == 0.0 {
            Value::int(r as i64)
        } else {
            Value::Float(r)
        })
    });
    (name, f)
}

#[test]
fn can_provide_custom_functions() {
    let mut functions = Functions::new();
    for (name, f) in [
        number_pair("custom_add", |x, y| x + y),
        number_pair("my_subtract", |x, y| x - y),
    ] {
        functions.register(name, vec![&["number"], &["number"]], false, f);
    }
    let options = Options {
        custom_functions: Some(functions),
    };
    let got = search("custom_add(`1`, `2`)", &j("{}"), Some(&options)).unwrap();
    assert!(py_eq(&got, &Value::int(3)), "{got:?}");
    let got = search("my_subtract(`10`, `3`)", &j("{}"), Some(&options)).unwrap();
    assert!(py_eq(&got, &Value::int(7)), "{got:?}");
    // The original functions still work, with or without the custom ones.
    let got = search("length(`[1, 2]`)", &j("{}"), None).unwrap();
    assert!(py_eq(&got, &Value::int(2)), "{got:?}");
    let got = search("length(`[1, 2]`)", &j("{}"), Some(&options)).unwrap();
    assert!(py_eq(&got, &Value::int(2)), "{got:?}");
    // A custom function's signature is checked like a built-in's.
    let e = search("custom_add(`1`)", &j("{}"), Some(&options)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::ArityError);
    let e = search("custom_add(`1`, 'x')", &j("{}"), Some(&options)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::JMESPathTypeError);
}

// TestPythonSpecificCases

#[test]
fn can_compare_strings() {
    let got = search("a < b", &j(r#"{"a": "2016", "b": "2017"}"#), None).unwrap();
    assert!(matches!(got, Value::Bool(true)), "{got:?}");
}

#[test]
fn can_handle_long_ints() {
    let data = j(r#"[{"a": 9223372036854775808}]"#);
    let got = search("[?a >= `1`].a", &data, None).unwrap();
    assert!(py_eq(&got, &j("[9223372036854775808]")), "{got:?}");
}

// test_custom_functions.py

#[test]
fn null_to_nonetype() {
    let mut functions = Functions::new();
    functions.register(
        "length0",
        vec![&["string", "array", "object", "null"]],
        false,
        Box::new(|args, _| {
            Ok(Value::int(match &args[0] {
                Value::Null => 0,
                Value::Str(s) => s.chars().count() as i64,
                Value::List(l) => l.len() as i64,
                Value::Dict(d) => d.len() as i64,
                _ => 0,
            }))
        }),
    );
    let options = Options {
        custom_functions: Some(functions),
    };
    let data = j(r#"{"a": {"b": [1, 2, 3]}}"#);
    let got = search("length0(a.b)", &data, Some(&options)).unwrap();
    assert!(py_eq(&got, &Value::int(3)), "{got:?}");
    let got = search("length0(a.c)", &data, Some(&options)).unwrap();
    assert!(py_eq(&got, &Value::int(0)), "{got:?}");
}

/// `datetime.datetime`, as far as jmespath looks at one: its name and `str()`.
#[derive(Debug)]
struct DateTime(&'static str);

impl Foreign for DateTime {
    fn type_name(&self) -> &str {
        "datetime"
    }
    fn str(&self) -> String {
        self.0.to_string()
    }
    fn to_number(&self) -> Result<Value, Error> {
        Err(Error::type_error(
            "int() argument must be a string, a bytes-like object or a real number, not 'datetime.datetime'",
        ))
    }
}

/// `decimal.Decimal` for whole numbers: a `numbers.Number` that compares exactly with ints and
/// floats.
#[derive(Debug)]
struct Decimal(BigInt);

impl Foreign for Decimal {
    fn type_name(&self) -> &str {
        "Decimal"
    }
    fn str(&self) -> String {
        self.0.to_string()
    }
    fn repr(&self) -> String {
        format!("Decimal('{}')", self.0)
    }
    fn is_number(&self) -> bool {
        true
    }
    fn eq(&self, other: &Value) -> bool {
        self.partial_cmp(other) == Some(Ordering::Equal)
    }
    fn partial_cmp(&self, other: &Value) -> Option<Ordering> {
        match other {
            Value::Int(i) => Some(self.0.cmp(i)),
            Value::Float(f) => cmp_int_float(&self.0, *f),
            _ => None,
        }
    }
    fn to_number(&self) -> Result<Value, Error> {
        Ok(Value::Int(self.0.clone()))
    }
}

fn datetimes() -> Value {
    Value::list(vec![
        Value::Foreign(Rc::new(DateTime("2026-12-01 10:00:00.123456"))),
        Value::Foreign(Rc::new(DateTime("2026-12-01 10:00:01.123456"))),
    ])
}

fn decimal(n: i64) -> Value {
    Value::Foreign(Rc::new(Decimal(BigInt::from(n))))
}

#[test]
fn can_max_datetimes() {
    // `to_string` falls back to `str()` for a value JSON cannot write (`default=str`).
    let result = search("max([*].to_string(@))", &datetimes(), None).unwrap();
    let Value::Str(text) = result else {
        panic!("not a string: {result:?}")
    };
    assert!(py_eq(
        &loads(&text).unwrap(),
        &Value::Str("2026-12-01 10:00:01.123456".into())
    ));
}

#[test]
fn can_handle_decimals_as_numeric_type() {
    let result = decimal(3);
    let data = Value::list(vec![Value::dict(
        [("a".to_string(), result.clone())].into_iter().collect(),
    )]);
    let found = search("[?a >= `1`].a", &data, None).unwrap();
    assert!(py_eq(&found, &Value::list(vec![result])), "{found:?}");
}

/// The rest of what Python's jmespath does with such objects, as the original answered for
/// `Decimal('3')` and `datetime(2026, 12, 1, 10, 0, 0, 123456)`.
#[test]
fn foreign_values_answer_as_the_python_objects_do() {
    let d = decimal(3);
    let ok = |e: &str, v: &Value| search(e, v, None).unwrap();
    let err = |e: &str, v: &Value| search(e, v, None).unwrap_err().message;
    assert_eq!(
        err("abs(@)", &d),
        "In function abs(), invalid type for value: 3, expected one of: ['number'], received: \"unknown\""
    );
    assert!(py_eq(&ok("type(@)", &d), &Value::Null));
    assert!(py_eq(&ok("to_string(@)", &d), &Value::Str("\"3\"".into())));
    assert!(py_eq(&ok("to_number(@)", &d), &Value::int(3)));
    assert!(py_eq(&ok("@ == `3`", &d), &Value::Bool(true)));
    assert!(py_eq(&ok("@ < `3.5`", &d), &Value::Bool(true)));
    assert!(py_eq(&ok("!@", &d), &Value::Bool(false)));
    assert_eq!(
        err("[@] | sort(@)", &d),
        "In function sort(), invalid type for value: 3, expected one of: ['array-string', 'array-number'], received: \"Decimal\""
    );
    let Value::List(times) = datetimes() else {
        unreachable!()
    };
    let t = &times[0];
    assert!(py_eq(&ok("type(@)", t), &Value::Null));
    assert!(py_eq(&ok("@ > `1`", t), &Value::Null));
    assert!(py_eq(&ok("!@", t), &Value::Bool(false)));
    let e = search("to_number(@)", t, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::TypeError);
    assert_eq!(
        e.message,
        "int() argument must be a string, a bytes-like object or a real number, not 'datetime.datetime'"
    );
    assert_eq!(
        err("contains(@, `1`)", t),
        "In function contains(), invalid type for value: 2026-12-01 10:00:00.123456, expected one of: ['array', 'string'], received: \"unknown\""
    );
}
