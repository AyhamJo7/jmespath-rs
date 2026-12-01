//! The package's API on values already in Rust: what `rust/app` and Rust callers use.

use super::errors::Error;
use super::interp::{CustomFunctions, Interpreter};
use super::parser;
use super::value::Value;

/// `jmespath.search(expression, data)` on values already in Rust.
pub fn search_value(expression: &str, data: &Value) -> Result<Value, Error> {
    search_with(expression, data, None)
}

/// `jmespath.search(expression, data, options=Options(custom_functions=...))`.
pub fn search_with(
    expression: &str,
    data: &Value,
    custom: Option<&dyn CustomFunctions>,
) -> Result<Value, Error> {
    let node = parser::parse(expression)?;
    Interpreter { custom }.visit(&node, data)
}

/// `jmespath.compile(expression).parsed`, the AST as the dicts `ast.py` builds.
pub fn compile_value(expression: &str) -> Result<Value, Error> {
    Ok(parser::parse(expression)?.to_value())
}

/// `json.loads` and `json.dumps(indent=4, ensure_ascii=False)`, as `jp.py` reads and prints.
pub fn loads(text: &str) -> Result<Value, Error> {
    super::json::loads(text)
}

pub fn dumps(value: &Value) -> Result<String, Error> {
    super::json::dumps_pretty(value)
}
