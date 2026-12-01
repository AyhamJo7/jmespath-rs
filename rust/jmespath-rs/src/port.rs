//! The Rust port of `jmespath/`.
//!
//! The engine lives in the submodules below (lexer, parser, interpreter, functions, and the
//! Python behaviour they rely on: `json`, `repr`, `pprint`, number rules); the functions here
//! are the package's exports as the bridge calls them, with values in the bridge's JSON form.

#![forbid(unsafe_code)]

pub mod api;
pub mod errors;
mod fmt;
mod functions;
pub mod interp;
mod json;
mod lexer;
pub mod parser;
pub mod surrogate;
pub mod value;

use std::str::FromStr;

use num_bigint::BigInt;
use num_traits::ToPrimitive;
use serde_json::{Map, Value as Json, json};

use errors::{Error, Kind};
use interp::Interpreter;
use value::{Dict, Value};

fn marker<'a>(map: &'a Map<String, Json>, name: &str) -> Option<&'a Json> {
    (map.len() == 1).then(|| map.get(name)).flatten()
}

/// A value from the bridge's JSON form (`$num`, `$int`, `$float` markers included).
fn from_json(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::int(i)
            } else if let Some(u) = n.as_u64() {
                Value::Int(BigInt::from(u))
            } else {
                Value::Float(n.as_f64().unwrap_or(f64::NAN))
            }
        }
        Json::String(s) => Value::Str(surrogate::escape(s).into_owned()),
        Json::Array(items) => Value::list(items.iter().map(from_json).collect()),
        Json::Object(map) => {
            if let Some(Json::String(s)) = marker(map, "$num") {
                return Value::Float(match s.as_str() {
                    "NaN" => f64::NAN,
                    "Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    _ => -0.0,
                });
            }
            if let Some(Json::String(s)) = marker(map, "$int")
                && let Ok(i) = BigInt::from_str(s)
            {
                return Value::Int(i);
            }
            if let Some(Json::String(s)) = marker(map, "$float")
                && let Ok(f) = f64::from_str(s)
            {
                return Value::Float(f);
            }
            if let Some(Json::Array(units)) = marker(map, "$utf16") {
                let units: Vec<u16> = units
                    .iter()
                    .filter_map(|u| u.as_u64().and_then(|u| u16::try_from(u).ok()))
                    .collect();
                let points: Vec<u32> = char::decode_utf16(units)
                    .map(|c| c.map_or_else(|e| u32::from(e.unpaired_surrogate()), u32::from))
                    .collect();
                return Value::Str(surrogate::encode(&points));
            }
            if marker(map, "$undefined").is_some() {
                return Value::Null;
            }
            Value::dict(
                map.iter()
                    .map(|(k, v)| (k.clone(), from_json(v)))
                    .collect::<Dict>(),
            )
        }
    }
}

/// A value in the bridge's JSON form.
fn to_json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => match i.to_i64() {
            Some(n) => json!(n),
            None => json!({"$int": i.to_string()}),
        },
        Value::Float(f) => {
            if f.is_nan() {
                json!({"$num": "NaN"})
            } else if f.is_infinite() {
                json!({"$num": if *f > 0.0 { "Infinity" } else { "-Infinity" }})
            } else if *f == 0.0 && f.is_sign_negative() {
                json!({"$num": "-0"})
            } else {
                json!(f)
            }
        }
        Value::Str(s) => match surrogate::to_utf8(s) {
            Ok(plain) => Json::String(plain),
            Err(_) => {
                let mut units = Vec::new();
                for cp in surrogate::points(s) {
                    match char::from_u32(cp) {
                        Some(c) => {
                            let mut buf = [0u16; 2];
                            units.extend(c.encode_utf16(&mut buf).iter().map(|u| u32::from(*u)));
                        }
                        None => units.push(cp),
                    }
                }
                json!({"$utf16": units})
            }
        },
        Value::List(items) => Json::Array(items.iter().map(to_json).collect()),
        Value::Dict(map) => {
            Json::Object(map.iter().map(|(k, v)| (k.clone(), to_json(v))).collect())
        }
        Value::Expref(_) => json!({"$object": "_Expression", "attrs": {}}),
        Value::Foreign(f) => json!({"$object": f.type_name(), "attrs": {}}),
    }
}

/// `Parser().parse(expression)` reached with something that is not a string: the cache lookup
/// hashes it, the lexer tests its truth and then iterates it.
fn non_string_expression(v: &Value) -> Error {
    match v {
        Value::List(_) | Value::Dict(_) => {
            Error::type_error(format!("unhashable type: '{}'", v.type_name()))
        }
        _ if !value::py_truthy(v) => Error::new(
            Kind::EmptyExpressionError,
            "Invalid JMESPath expression: cannot be empty.",
        ),
        _ => Error::type_error(format!("'{}' object is not iterable", v.type_name())),
    }
}

fn expression_text(expression: &Json) -> Result<String, String> {
    match from_json(expression) {
        Value::Str(s) => Ok(s),
        other => Err(non_string_expression(&other).bridged()),
    }
}

/// Port of `compile` (`jmespath/__init__.py:7`).
pub fn compile(expression: serde_json::Value) -> Result<serde_json::Value, String> {
    let text = expression_text(&expression)?;
    let parsed = api::compile(&text).map_err(|e| e.bridged())?.parsed_value();
    Ok(json!({
        "$object": "ParsedResult",
        "attrs": {"expression": text, "parsed": to_json(&parsed)},
    }))
}

/// Port of `search` (`jmespath/__init__.py:11`).
///
/// `options` defaults to `None` in the source.
pub fn search(
    expression: serde_json::Value,
    data: serde_json::Value,
    options: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let text = expression_text(&expression)?;
    let node = parser::parse(&text).map_err(|e| e.bridged())?;
    let options = options.map(|o| from_json(&o)).unwrap_or(Value::Null);
    if !matches!(options, Value::Null) {
        return Err(Error::new(
            Kind::AttributeError,
            format!(
                "'{}' object has no attribute 'dict_cls'",
                options.type_name()
            ),
        )
        .bridged());
    }
    let result = Interpreter { custom: None }
        .visit(&node, &from_json(&data))
        .map_err(|e| e.bridged())?;
    Ok(to_json(&result))
}

fn build(pairs: Vec<(&str, Json)>) -> Result<Json, String> {
    Ok(Json::Object(
        pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    ))
}

fn ty(name: &str) -> (&'static str, Json) {
    ("type", Json::String(name.to_string()))
}

/// Port of `comparator` (`jmespath/ast.py:5`).
pub fn comparator(
    name: serde_json::Value,
    first: serde_json::Value,
    second: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("comparator"),
        ("children", json!([first, second])),
        ("value", name),
    ])
}

/// Port of `current_node` (`jmespath/ast.py:9`).
pub fn current_node() -> Result<serde_json::Value, String> {
    build(vec![ty("current"), ("children", json!([]))])
}

/// Port of `expref` (`jmespath/ast.py:13`).
pub fn expref(expression: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("expref"), ("children", json!([expression]))])
}

/// Port of `function_expression` (`jmespath/ast.py:17`).
pub fn function_expression(
    name: serde_json::Value,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("function_expression"),
        ("children", args),
        ("value", name),
    ])
}

/// Port of `field` (`jmespath/ast.py:21`).
pub fn field(name: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("field"), ("children", json!([])), ("value", name)])
}

/// Port of `filter_projection` (`jmespath/ast.py:25`).
pub fn filter_projection(
    left: serde_json::Value,
    right: serde_json::Value,
    comparator: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("filter_projection"),
        ("children", json!([left, right, comparator])),
    ])
}

/// Port of `flatten` (`jmespath/ast.py:29`).
pub fn flatten(node: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("flatten"), ("children", json!([node]))])
}

/// Port of `identity` (`jmespath/ast.py:33`).
pub fn identity() -> Result<serde_json::Value, String> {
    build(vec![ty("identity"), ("children", json!([]))])
}

/// Port of `index` (`jmespath/ast.py:37`).
pub fn index(index: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("index"), ("value", index), ("children", json!([]))])
}

/// Port of `index_expression` (`jmespath/ast.py:41`).
pub fn index_expression(children: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("index_expression"), ("children", children)])
}

/// Port of `key_val_pair` (`jmespath/ast.py:45`).
pub fn key_val_pair(
    key_name: serde_json::Value,
    node: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("key_val_pair"),
        ("children", json!([node])),
        ("value", key_name),
    ])
}

/// Port of `literal` (`jmespath/ast.py:49`).
pub fn literal(literal_value: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![
        ty("literal"),
        ("value", literal_value),
        ("children", json!([])),
    ])
}

/// Port of `multi_select_dict` (`jmespath/ast.py:53`).
pub fn multi_select_dict(nodes: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("multi_select_dict"), ("children", nodes)])
}

/// Port of `multi_select_list` (`jmespath/ast.py:57`).
pub fn multi_select_list(nodes: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("multi_select_list"), ("children", nodes)])
}

/// Port of `or_expression` (`jmespath/ast.py:61`).
pub fn or_expression(
    left: serde_json::Value,
    right: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("or_expression"),
        ("children", json!([left, right])),
    ])
}

/// Port of `and_expression` (`jmespath/ast.py:65`).
pub fn and_expression(
    left: serde_json::Value,
    right: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("and_expression"),
        ("children", json!([left, right])),
    ])
}

/// Port of `not_expression` (`jmespath/ast.py:69`).
pub fn not_expression(expr: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("not_expression"), ("children", json!([expr]))])
}

/// Port of `pipe` (`jmespath/ast.py:73`).
pub fn pipe(
    left: serde_json::Value,
    right: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![ty("pipe"), ("children", json!([left, right]))])
}

/// Port of `projection` (`jmespath/ast.py:77`).
pub fn projection(
    left: serde_json::Value,
    right: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![ty("projection"), ("children", json!([left, right]))])
}

/// Port of `subexpression` (`jmespath/ast.py:81`).
pub fn subexpression(children: serde_json::Value) -> Result<serde_json::Value, String> {
    build(vec![ty("subexpression"), ("children", children)])
}

/// Port of `slice` (`jmespath/ast.py:85`).
pub fn slice(
    start: serde_json::Value,
    end: serde_json::Value,
    step: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![ty("slice"), ("children", json!([start, end, step]))])
}

/// Port of `value_projection` (`jmespath/ast.py:89`).
pub fn value_projection(
    left: serde_json::Value,
    right: serde_json::Value,
) -> Result<serde_json::Value, String> {
    build(vec![
        ty("value_projection"),
        ("children", json!([left, right])),
    ])
}

/// Port of `with_str_method` (`jmespath/compat.py:10`).
pub fn with_str_method(cls: serde_json::Value) -> Result<serde_json::Value, String> {
    Ok(cls)
}

/// Port of `with_repr_method` (`jmespath/compat.py:14`).
pub fn with_repr_method(cls: serde_json::Value) -> Result<serde_json::Value, String> {
    Ok(cls)
}
