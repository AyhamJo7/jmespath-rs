//! `tests/test_functions.py`, `tests/test_search.py` and `tests/test_custom_functions.py`, ported.
//!
//! Not ported: `test_can_max_datetimes` and `test_can_handle_decimals_as_numeric_type` hand the
//! interpreter Python `datetime` and `Decimal` objects; the Rust `Value` holds JSON's types (an
//! unbounded `int` included), so there is nothing to pass. `test_can_handle_long_ints`, skipped on
//! Python 3, is ported with an int beyond i64.

use jmespath_rs::port::api::{ErrorKind, Functions, Options, Value, loads, search};
use jmespath_rs::port::value::py_eq;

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
