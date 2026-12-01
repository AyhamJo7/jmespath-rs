//! The package's API in Rust, as Python callers use `jmespath`: `compile`, `search`,
//! `Options` with custom functions, `Parser` with its cache, `ParsedResult`, and
//! `Lexer().tokenize`. `rust/app` (the `jp` binary) and the tests use it.

use std::cell::RefCell;
use std::fmt;

use indexmap::IndexMap;

pub use super::errors::{Error, Kind as ErrorKind};
use super::fmt::{repr, str_of};
use super::functions::validate_signature;
use super::interp::{CustomFunctions, Interpreter};
pub use super::lexer::Token;
use super::lexer::{self, Failure};
pub use super::parser::{Kind as NodeKind, Node};
pub use super::value::{Dict, Value};

/// `Parser._MAX_SIZE`: how many parsed expressions the cache keeps.
pub const MAX_SIZE: usize = 512;

thread_local! {
    /// `Parser._CACHE`. Python shares one dict between threads behind the GIL; here each thread
    /// keeps its own, which cannot be corrupted by another thread.
    static CACHE: RefCell<IndexMap<String, ParsedResult>> = RefCell::new(IndexMap::new());
}

/// `ParsedResult`: an expression and its AST.
#[derive(Clone, Debug)]
pub struct ParsedResult {
    pub expression: String,
    pub parsed: Node,
}

impl ParsedResult {
    /// `ParsedResult.search(value, options)`.
    pub fn search(&self, data: &Value, options: Option<&Options>) -> Result<Value, Error> {
        let custom = options
            .and_then(|o| o.custom_functions.as_ref())
            .map(|f| f as &dyn CustomFunctions);
        Interpreter { custom }.visit(&self.parsed, data)
    }

    /// `ParsedResult._render_dot_file()`: the AST in Graphviz's dot format.
    pub fn render_dot_file(&self) -> Result<String, Error> {
        render_dot(&self.parsed)
    }

    /// `ParsedResult.parsed` as the dicts `ast.py` builds.
    pub fn parsed_value(&self) -> Value {
        self.parsed.to_value()
    }
}

/// `repr(parsed_result)`: the repr of its AST dict.
impl fmt::Display for ParsedResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&repr(&self.parsed.to_value(), false))
    }
}

/// `jmespath.parser.Parser`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Parser;

impl Parser {
    pub fn new() -> Self {
        Self
    }

    /// `Parser().parse(expression)`, from the cache when this thread parsed it before.
    pub fn parse(&self, expression: &str) -> Result<ParsedResult, Error> {
        if let Some(hit) = CACHE.with(|c| c.borrow().get(expression).cloned()) {
            return Ok(hit);
        }
        let parsed = ParsedResult {
            expression: expression.to_string(),
            parsed: super::parser::parse(expression)?,
        };
        CACHE.with(|c| {
            let mut cache = c.borrow_mut();
            if cache.len() >= MAX_SIZE {
                cache.shift_remove_index(0);
            }
            cache.insert(expression.to_string(), parsed.clone());
        });
        Ok(parsed)
    }

    /// `Parser.purge()`: empties this thread's cache.
    pub fn purge() {
        CACHE.with(|c| c.borrow_mut().clear());
    }

    /// How many expressions the cache holds now.
    pub fn cache_len() -> usize {
        CACHE.with(|c| c.borrow().len())
    }
}

/// `jmespath.compile(expression)`.
pub fn compile(expression: &str) -> Result<ParsedResult, Error> {
    Parser::new().parse(expression)
}

/// `jmespath.search(expression, data, options)`.
pub fn search(expression: &str, data: &Value, options: Option<&Options>) -> Result<Value, Error> {
    compile(expression)?.search(data, options)
}

/// `jmespath.search(expression, data)` without options.
pub fn search_value(expression: &str, data: &Value) -> Result<Value, Error> {
    search(expression, data, None)
}

/// `Lexer().tokenize(expression)`. A `LexerError` raised outside the parser has no expression,
/// so its text says `None` there, as the original's does.
pub fn tokenize(expression: &str) -> Result<Vec<Token>, Error> {
    lexer::tokenize(expression).map_err(|f| match f {
        Failure::Empty => Error::new(
            ErrorKind::EmptyExpressionError,
            "Invalid JMESPath expression: cannot be empty.",
        ),
        Failure::Lex(e) => lexer::lexer_error(&e, "None"),
    })
}

/// `Functions().call_function(name, args)`: a built-in function on values already evaluated.
pub fn call_function(name: &str, args: &[Value]) -> Result<Value, Error> {
    super::functions::call(name, args, &Interpreter { custom: None })
}

/// `int(text)` for a string, as Python parses it.
pub fn py_int(text: &str) -> Option<num_bigint::BigInt> {
    super::functions::py_int(text)
}

/// `repr(value)`.
pub fn py_repr(value: &Value) -> String {
    repr(value, false)
}

/// `repr(value)` with dict items sorted by key, as `pprint` writes them.
pub fn py_repr_sorted(value: &Value) -> String {
    repr(value, true)
}

/// `str(value)`, as `%s` formats it.
pub fn py_str(value: &Value) -> String {
    str_of(value)
}

/// `value[key]` for a string key, with Python's errors: `KeyError` for a missing key, `TypeError`
/// for a value that is not a dict.
pub fn subscript<'a>(value: &'a Value, key: &str) -> Result<&'a Value, Error> {
    match value {
        Value::Dict(d) => d
            .get(key)
            .ok_or_else(|| Error::new(ErrorKind::KeyError, super::fmt::str_repr(key))),
        Value::List(_) => Err(Error::type_error(
            "list indices must be integers or slices, not str",
        )),
        Value::Str(_) => Err(Error::type_error(
            "string indices must be integers, not 'str'",
        )),
        other => Err(Error::type_error(format!(
            "'{}' object is not subscriptable",
            other.type_name()
        ))),
    }
}

/// `json.loads(text)` as `jp.py` reads its input.
pub fn loads(text: &str) -> Result<Value, Error> {
    super::json::loads(text)
}

/// `json.dumps(value)` with its default arguments.
pub fn dumps_default(value: &Value) -> Result<String, Error> {
    super::json::dumps_default(value)
}

/// `json.dumps(value, indent=4, ensure_ascii=False)` as `jp.py` prints a result.
pub fn dumps(value: &Value) -> Result<String, Error> {
    super::json::dumps_pretty(value)
}

/// A custom function's implementation: the arguments, already checked against its signature,
/// and the interpreter, to evaluate an `&expr` argument.
pub type Function = Box<dyn Fn(&[Value], &Interpreter<'_>) -> Result<Value, Error>>;

/// A `Functions` subclass: functions registered with their `@signature`, looked up before the
/// built-ins, which stay available.
#[derive(Default)]
pub struct Functions {
    table: IndexMap<String, (Vec<&'static [&'static str]>, bool, Function)>,
}

impl Functions {
    pub fn new() -> Self {
        Self::default()
    }

    /// `@signature({'types': [...]}, ...)` on `_func_<name>`: one list of accepted types per
    /// parameter (`"number"`, `"array-string"`, an empty list for any), and whether the last
    /// parameter is variadic.
    pub fn register(
        &mut self,
        name: &str,
        params: Vec<&'static [&'static str]>,
        variadic: bool,
        function: Function,
    ) {
        self.table
            .insert(name.to_string(), (params, variadic, function));
    }
}

impl CustomFunctions for Functions {
    fn call(
        &self,
        name: &str,
        args: &[Value],
        interp: &Interpreter<'_>,
    ) -> Option<Result<Value, Error>> {
        let (params, variadic, function) = self.table.get(name)?;
        Some(
            validate_signature(args, params, *variadic, name).and_then(|()| function(args, interp)),
        )
    }
}

/// `jmespath.Options`. `dict_cls` has no counterpart: every object the interpreter builds keeps
/// its keys in insertion order, as `OrderedDict` does.
#[derive(Default)]
pub struct Options {
    pub custom_functions: Option<Functions>,
}

/// Whether `ast.py` gives this node a `value` key.
fn has_value(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Comparator
            | NodeKind::FunctionExpression
            | NodeKind::Field
            | NodeKind::Index
            | NodeKind::KeyValPair
            | NodeKind::Literal
    )
}

/// `GraphvizVisitor().visit(node)`.
pub fn render_dot(node: &Node) -> Result<String, Error> {
    let mut lines = vec!["digraph AST {".to_string()];
    let mut count = 1;
    let current = format!("{}{count}", node.kind.name());
    count += 1;
    visit_dot(node, &current, &mut lines, &mut count)?;
    lines.push("}".to_string());
    Ok(lines.join("\n"))
}

fn visit_dot(
    node: &Node,
    current: &str,
    lines: &mut Vec<String>,
    count: &mut usize,
) -> Result<(), Error> {
    let value = if has_value(node.kind) {
        str_of(&node.value)
    } else {
        String::new()
    };
    lines.push(format!(
        "{current} [label=\"{}({value})\"]",
        node.kind.name()
    ));
    if node.kind == NodeKind::Slice {
        // A slice's children are its numbers: `child['type']` fails on the first one.
        let first = match &node.slice[0] {
            Some(_) => "int",
            None => "NoneType",
        };
        return Err(Error::type_error(format!(
            "'{first}' object is not subscriptable"
        )));
    }
    for child in &node.children {
        let name = format!("{}{}", child.kind.name(), *count);
        *count += 1;
        lines.push(format!("  {current} -> {name}"));
        visit_dot(child, &name, lines, count)?;
    }
    Ok(())
}
