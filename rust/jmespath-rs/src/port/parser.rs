//! `jmespath/parser.py` and `jmespath/ast.py`: a Pratt parser that builds the same nodes.

use num_bigint::BigInt;

use super::errors::{Error, Kind as ErrorKind};
use super::fmt::{str_list_repr, str_of};
use super::lexer::{self, Failure, Token};
use super::value::{Dict, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comparator,
    Current,
    Expref,
    FunctionExpression,
    Field,
    FilterProjection,
    Flatten,
    Identity,
    Index,
    IndexExpression,
    KeyValPair,
    Literal,
    MultiSelectDict,
    MultiSelectList,
    OrExpression,
    AndExpression,
    NotExpression,
    Pipe,
    Projection,
    Subexpression,
    Slice,
    ValueProjection,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Comparator => "comparator",
            Self::Current => "current",
            Self::Expref => "expref",
            Self::FunctionExpression => "function_expression",
            Self::Field => "field",
            Self::FilterProjection => "filter_projection",
            Self::Flatten => "flatten",
            Self::Identity => "identity",
            Self::Index => "index",
            Self::IndexExpression => "index_expression",
            Self::KeyValPair => "key_val_pair",
            Self::Literal => "literal",
            Self::MultiSelectDict => "multi_select_dict",
            Self::MultiSelectList => "multi_select_list",
            Self::OrExpression => "or_expression",
            Self::AndExpression => "and_expression",
            Self::NotExpression => "not_expression",
            Self::Pipe => "pipe",
            Self::Projection => "projection",
            Self::Subexpression => "subexpression",
            Self::Slice => "slice",
            Self::ValueProjection => "value_projection",
        }
    }
}

/// An AST node: `{"type", "children", "value"}`. A slice's children are numbers, kept in `slice`.
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub children: Vec<Node>,
    pub value: Value,
    pub slice: [Option<BigInt>; 3],
}

impl Node {
    pub fn new(kind: Kind, children: Vec<Node>) -> Self {
        Self {
            kind,
            children,
            value: Value::Null,
            slice: [None, None, None],
        }
    }

    pub fn with_value(kind: Kind, children: Vec<Node>, value: Value) -> Self {
        Self {
            value,
            ..Self::new(kind, children)
        }
    }

    /// The dict `ast.py` builds, keys in its order.
    pub fn to_value(&self) -> Value {
        let ty = || ("type".to_string(), Value::Str(self.kind.name().to_string()));
        let children = || {
            let list = if self.kind == Kind::Slice {
                self.slice
                    .iter()
                    .map(|p| p.clone().map_or(Value::Null, Value::Int))
                    .collect()
            } else {
                self.children.iter().map(Node::to_value).collect()
            };
            ("children".to_string(), Value::list(list))
        };
        let value = || ("value".to_string(), self.value.clone());
        let pairs = match self.kind {
            Kind::Index | Kind::Literal => vec![ty(), value(), children()],
            Kind::Comparator | Kind::FunctionExpression | Kind::Field | Kind::KeyValPair => {
                vec![ty(), children(), value()]
            }
            _ => vec![ty(), children()],
        };
        Value::dict(pairs.into_iter().collect::<Dict>())
    }
}

fn binding_power(kind: &str) -> u8 {
    match kind {
        "pipe" => 1,
        "or" => 2,
        "and" => 3,
        "eq" | "gt" | "lt" | "gte" | "lte" | "ne" => 5,
        "flatten" => 9,
        "star" => 20,
        "filter" => 21,
        "dot" => 40,
        "not" => 45,
        "lbrace" => 50,
        "lbracket" => 55,
        "lparen" => 60,
        _ => 0,
    }
}

const PROJECTION_STOP: u8 = 10;

/// A parse failure before the expression is known to the error.
enum Fail {
    Empty,
    Lex(lexer::LexError),
    Parse {
        position: usize,
        value: Value,
        kind: String,
        message: String,
    },
    Incomplete,
}

type R<T> = Result<T, Fail>;

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

fn parse_error(token: &Token, message: impl Into<String>) -> Fail {
    Fail::Parse {
        position: token.start,
        value: token.value.clone(),
        kind: token.kind.to_string(),
        message: message.into(),
    }
}

impl Parser {
    /// `self._tokens[self._index + n]`, wrapping a negative index from the end as Python does.
    fn token(&self, n: isize) -> &Token {
        let i = self.index as isize + n;
        let len = self.tokens.len() as isize;
        let i = if i < 0 { i + len } else { i };
        &self.tokens[i.clamp(0, len - 1) as usize]
    }

    fn current(&self) -> &'static str {
        self.token(0).kind
    }

    fn lookahead(&self, n: isize) -> &'static str {
        self.token(n).kind
    }

    fn advance(&mut self) {
        self.index += 1;
    }

    fn expression(&mut self, bp: u8) -> R<Node> {
        let left_token = self.token(0).clone();
        self.advance();
        let mut left = self.nud(&left_token)?;
        let mut current = self.current();
        while bp < binding_power(current) {
            if !has_led(current) {
                let t = self.token(0).clone();
                return Err(parse_error(&t, "invalid token"));
            }
            self.advance();
            left = self.led(current, left)?;
            current = self.current();
        }
        Ok(left)
    }

    fn nud(&mut self, token: &Token) -> R<Node> {
        match token.kind {
            "literal" => Ok(Node::with_value(Kind::Literal, vec![], token.value.clone())),
            "unquoted_identifier" => Ok(Node::with_value(Kind::Field, vec![], token.value.clone())),
            "quoted_identifier" => {
                let field = Node::with_value(Kind::Field, vec![], token.value.clone());
                if self.current() == "lparen" {
                    let t = self.token(0).clone();
                    return Err(Fail::Parse {
                        position: 0,
                        value: t.value,
                        kind: t.kind.to_string(),
                        message: "Quoted identifier not allowed for function names.".into(),
                    });
                }
                Ok(field)
            }
            "star" => {
                let left = Node::new(Kind::Identity, vec![]);
                let right = if self.current() == "rbracket" {
                    Node::new(Kind::Identity, vec![])
                } else {
                    self.projection_rhs(binding_power("star"))?
                };
                Ok(Node::new(Kind::ValueProjection, vec![left, right]))
            }
            "filter" => self.led_filter(Node::new(Kind::Identity, vec![])),
            "lbrace" => self.multi_select_hash(),
            "lparen" => {
                let expression = self.expression(0)?;
                self.match_token("rparen")?;
                Ok(expression)
            }
            "flatten" => {
                let left = Node::new(Kind::Flatten, vec![Node::new(Kind::Identity, vec![])]);
                let right = self.projection_rhs(binding_power("flatten"))?;
                Ok(Node::new(Kind::Projection, vec![left, right]))
            }
            "not" => {
                let expr = self.expression(binding_power("not"))?;
                Ok(Node::new(Kind::NotExpression, vec![expr]))
            }
            "lbracket" => {
                if matches!(self.current(), "number" | "colon") {
                    let right = self.index_expression()?;
                    self.project_if_slice(Node::new(Kind::Identity, vec![]), right)
                } else if self.current() == "star" && self.lookahead(1) == "rbracket" {
                    self.advance();
                    self.advance();
                    let right = self.projection_rhs(binding_power("star"))?;
                    Ok(Node::new(
                        Kind::Projection,
                        vec![Node::new(Kind::Identity, vec![]), right],
                    ))
                } else {
                    self.multi_select_list()
                }
            }
            "current" => Ok(Node::new(Kind::Current, vec![])),
            "expref" => {
                let expression = self.expression(binding_power("expref"))?;
                Ok(Node::new(Kind::Expref, vec![expression]))
            }
            "eof" => Err(Fail::Incomplete),
            _ => Err(parse_error(token, "invalid token")),
        }
    }

    fn led(&mut self, kind: &str, left: Node) -> R<Node> {
        match kind {
            "dot" => {
                if self.current() != "star" {
                    let right = self.dot_rhs(binding_power("dot"))?;
                    if left.kind == Kind::Subexpression {
                        let mut left = left;
                        left.children.push(right);
                        Ok(left)
                    } else {
                        Ok(Node::new(Kind::Subexpression, vec![left, right]))
                    }
                } else {
                    self.advance();
                    let right = self.projection_rhs(binding_power("dot"))?;
                    Ok(Node::new(Kind::ValueProjection, vec![left, right]))
                }
            }
            "pipe" => {
                let right = self.expression(binding_power("pipe"))?;
                Ok(Node::new(Kind::Pipe, vec![left, right]))
            }
            "or" => {
                let right = self.expression(binding_power("or"))?;
                Ok(Node::new(Kind::OrExpression, vec![left, right]))
            }
            "and" => {
                let right = self.expression(binding_power("and"))?;
                Ok(Node::new(Kind::AndExpression, vec![left, right]))
            }
            "lparen" => {
                if left.kind != Kind::Field {
                    let prev = self.token(-2).clone();
                    let message = format!("Invalid function name '{}'", str_of(&prev.value));
                    return Err(parse_error(&prev, message));
                }
                let name = left.value;
                let mut args = Vec::new();
                while self.current() != "rparen" {
                    let expression = self.expression(0)?;
                    if self.current() == "comma" {
                        self.match_token("comma")?;
                    }
                    args.push(expression);
                }
                self.match_token("rparen")?;
                Ok(Node::with_value(Kind::FunctionExpression, args, name))
            }
            "filter" => self.led_filter(left),
            "eq" | "ne" | "gt" | "gte" | "lt" | "lte" => {
                let right = self.expression(binding_power(kind))?;
                Ok(Node::with_value(
                    Kind::Comparator,
                    vec![left, right],
                    Value::Str(kind.to_string()),
                ))
            }
            "flatten" => {
                let left = Node::new(Kind::Flatten, vec![left]);
                let right = self.projection_rhs(binding_power("flatten"))?;
                Ok(Node::new(Kind::Projection, vec![left, right]))
            }
            "lbracket" => {
                if matches!(self.current(), "number" | "colon") {
                    let right = self.index_expression()?;
                    if left.kind == Kind::IndexExpression {
                        let mut left = left;
                        left.children.push(right);
                        Ok(left)
                    } else {
                        self.project_if_slice(left, right)
                    }
                } else {
                    self.match_token("star")?;
                    self.match_token("rbracket")?;
                    let right = self.projection_rhs(binding_power("star"))?;
                    Ok(Node::new(Kind::Projection, vec![left, right]))
                }
            }
            // `has_led` is checked first: only the kinds above reach here.
            _ => Err(parse_error(&self.token(0).clone(), "invalid token")),
        }
    }

    fn led_filter(&mut self, left: Node) -> R<Node> {
        let condition = self.expression(0)?;
        self.match_token("rbracket")?;
        let right = if self.current() == "flatten" {
            Node::new(Kind::Identity, vec![])
        } else {
            self.projection_rhs(binding_power("filter"))?
        };
        Ok(Node::new(
            Kind::FilterProjection,
            vec![left, right, condition],
        ))
    }

    fn index_expression(&mut self) -> R<Node> {
        if self.lookahead(0) == "colon" || self.lookahead(1) == "colon" {
            return self.slice_expression();
        }
        let node = Node::with_value(Kind::Index, vec![], self.token(0).value.clone());
        self.advance();
        self.match_token("rbracket")?;
        Ok(node)
    }

    fn slice_expression(&mut self) -> R<Node> {
        let mut parts: [Option<BigInt>; 3] = [None, None, None];
        let mut index = 0;
        let mut current = self.current();
        while current != "rbracket" && index < 3 {
            if current == "colon" {
                index += 1;
                if index == 3 {
                    return Err(parse_error(&self.token(0).clone(), "syntax error"));
                }
                self.advance();
            } else if current == "number" {
                if let Value::Int(n) = &self.token(0).value {
                    parts[index] = Some(n.clone());
                }
                self.advance();
            } else {
                return Err(parse_error(&self.token(0).clone(), "syntax error"));
            }
            current = self.current();
        }
        self.match_token("rbracket")?;
        let mut node = Node::new(Kind::Slice, vec![]);
        node.slice = parts;
        Ok(node)
    }

    fn project_if_slice(&mut self, left: Node, right: Node) -> R<Node> {
        let is_slice = right.kind == Kind::Slice;
        let index_expr = Node::new(Kind::IndexExpression, vec![left, right]);
        if is_slice {
            let rhs = self.projection_rhs(binding_power("star"))?;
            Ok(Node::new(Kind::Projection, vec![index_expr, rhs]))
        } else {
            Ok(index_expr)
        }
    }

    fn multi_select_list(&mut self) -> R<Node> {
        let mut expressions = Vec::new();
        loop {
            expressions.push(self.expression(0)?);
            if self.current() == "rbracket" {
                break;
            }
            self.match_token("comma")?;
        }
        self.match_token("rbracket")?;
        Ok(Node::new(Kind::MultiSelectList, expressions))
    }

    fn multi_select_hash(&mut self) -> R<Node> {
        let mut pairs = Vec::new();
        loop {
            let key_token = self.token(0).clone();
            self.match_multiple(&["quoted_identifier", "unquoted_identifier"])?;
            self.match_token("colon")?;
            let value = self.expression(0)?;
            pairs.push(Node::with_value(
                Kind::KeyValPair,
                vec![value],
                key_token.value,
            ));
            if self.current() == "comma" {
                self.match_token("comma")?;
            } else if self.current() == "rbrace" {
                self.match_token("rbrace")?;
                break;
            }
        }
        Ok(Node::new(Kind::MultiSelectDict, pairs))
    }

    fn projection_rhs(&mut self, bp: u8) -> R<Node> {
        let current = self.current();
        if binding_power(current) < PROJECTION_STOP {
            Ok(Node::new(Kind::Identity, vec![]))
        } else if current == "lbracket" || current == "filter" {
            self.expression(bp)
        } else if current == "dot" {
            self.match_token("dot")?;
            self.dot_rhs(bp)
        } else {
            Err(parse_error(&self.token(0).clone(), "syntax error"))
        }
    }

    fn dot_rhs(&mut self, bp: u8) -> R<Node> {
        let lookahead = self.current();
        match lookahead {
            "quoted_identifier" | "unquoted_identifier" | "star" => self.expression(bp),
            "lbracket" => {
                self.match_token("lbracket")?;
                self.multi_select_list()
            }
            "lbrace" => {
                self.match_token("lbrace")?;
                self.multi_select_hash()
            }
            _ => {
                let t = self.token(0).clone();
                let allowed = str_list_repr(&[
                    "quoted_identifier",
                    "unquoted_identifier",
                    "lbracket",
                    "lbrace",
                ]);
                let message = format!("Expecting: {allowed}, got: {}", t.kind);
                Err(parse_error(&t, message))
            }
        }
    }

    fn match_token(&mut self, kind: &str) -> R<()> {
        if self.current() == kind {
            self.advance();
            Ok(())
        } else {
            Err(self.maybe_eof(kind.to_string()))
        }
    }

    fn match_multiple(&mut self, kinds: &[&str]) -> R<()> {
        if !kinds.contains(&self.current()) {
            return Err(self.maybe_eof(str_list_repr(kinds)));
        }
        self.advance();
        Ok(())
    }

    fn maybe_eof(&self, expected: String) -> Fail {
        let token = self.token(0);
        if token.kind == "eof" {
            return Fail::Incomplete;
        }
        let message = format!("Expecting: {expected}, got: {}", token.kind);
        parse_error(token, message)
    }
}

fn has_led(kind: &str) -> bool {
    matches!(
        kind,
        "dot"
            | "pipe"
            | "or"
            | "and"
            | "lparen"
            | "filter"
            | "eq"
            | "ne"
            | "gt"
            | "gte"
            | "lt"
            | "lte"
            | "flatten"
            | "lbracket"
    )
}

/// `Parser().parse(expression).parsed`, or the error `parse` raises.
pub fn parse(expression: &str) -> Result<Node, Error> {
    let fail = match parse_tokens(expression) {
        Ok(node) => return Ok(node),
        Err(f) => f,
    };
    Err(match fail {
        Fail::Empty => Error::new(
            ErrorKind::EmptyExpressionError,
            "Invalid JMESPath expression: cannot be empty.",
        ),
        Fail::Lex(e) => lexer::lexer_error(&e, expression),
        Fail::Incomplete => {
            let underline = format!("{}^", " ".repeat(super::surrogate::len(expression) + 1));
            Error::new(
                ErrorKind::IncompleteExpressionError,
                format!(
                    "Invalid jmespath expression: Incomplete expression:\n\"{expression}\"\n{underline}"
                ),
            )
        }
        Fail::Parse {
            position,
            value,
            kind,
            message,
        } => {
            let underline = format!("{}^", " ".repeat(position + 1));
            Error::new(
                ErrorKind::ParseError,
                format!(
                    "{message}: Parse error at column {position}, token \"{}\" ({}), for expression:\n\"{expression}\"\n{underline}",
                    str_of(&value),
                    kind.to_uppercase()
                ),
            )
        }
    })
}

fn parse_tokens(expression: &str) -> R<Node> {
    let tokens = lexer::tokenize(expression).map_err(|f| match f {
        Failure::Empty => Fail::Empty,
        Failure::Lex(e) => Fail::Lex(e),
    })?;
    let mut p = Parser { tokens, index: 0 };
    let parsed = p.expression(0)?;
    if p.current() != "eof" {
        let t = p.token(0).clone();
        let message = format!("Unexpected token: {}", str_of(&t.value));
        return Err(parse_error(&t, message));
    }
    Ok(parsed)
}
