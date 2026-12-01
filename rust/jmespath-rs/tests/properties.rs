//! `extra/test_hypothesis.py`, ported: the same properties, checked on inputs drawn from a seeded
//! generator instead of hypothesis's strategies. `JP_MAX_EXAMPLES` sets how many (1000 by
//! default, as in the original); `JP_SEED` picks another draw.

use jmespath_rs::port::api::{Dict, ErrorKind, Parser, Value, call_function, tokenize};
use jmespath_rs::port::value::{Op, py_compare, py_eq};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// `st.text()`, leaning on the characters the grammar uses so that some strings parse.
    fn text(&mut self) -> String {
        const SYNTAX: &[char] = &[
            '.', '[', ']', '{', '}', '(', ')', '*', '@', '&', '|', '!', '<', '>', '=', ',', ':',
            '\'', '"', '`', '\\', '-', '?', ' ', 'a', 'b', 'f', 'o', 'z', '0', '1', '9', '_',
        ];
        const OTHER: &[char] = &['é', '日', '😀', '\u{0}', '\n', '\t', '\u{200d}', 'İ', 'ß'];
        let len = self.below(12);
        (0..len)
            .map(|_| match self.below(10) {
                0 => OTHER[self.below(OTHER.len())],
                _ => SYNTAX[self.below(SYNTAX.len())],
            })
            .collect()
    }

    /// `JSON_NUMBERS`: integers (beyond i64 too) and finite floats.
    fn number(&mut self) -> Value {
        match self.below(4) {
            0 => Value::int(self.next() as i64 % 1000),
            1 => Value::Int(num_bigint::BigInt::from(self.next()) * 1_000_000_007u64),
            2 => Value::Float(f64::from_bits(self.next()) % 1e6),
            _ => Value::Float((self.next() as i64 as f64) / 7.0),
        }
        .finite_or(Value::int(0))
    }

    /// `RANDOM_JSON`.
    fn json(&mut self, depth: usize) -> Value {
        let leaf = depth == 0 || self.below(3) == 0;
        match self.below(if leaf { 4 } else { 6 }) {
            0 => self.number(),
            1 => Value::Bool(self.below(2) == 0),
            2 => Value::Str(self.text()),
            3 => Value::Null,
            4 => Value::list((0..self.below(4)).map(|_| self.json(depth - 1)).collect()),
            _ => Value::dict(
                (0..self.below(4))
                    .map(|_| (self.text(), self.json(depth - 1)))
                    .collect::<Dict>(),
            ),
        }
    }
}

trait Finite {
    fn finite_or(self, other: Value) -> Value;
}

impl Finite for Value {
    fn finite_or(self, other: Value) -> Value {
        match self {
            Value::Float(f) if !f.is_finite() => other,
            v => v,
        }
    }
}

fn examples() -> usize {
    std::env::var("JP_MAX_EXAMPLES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000)
}

fn rng(salt: u64) -> Rng {
    let seed = std::env::var("JP_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0x9e37_79b9_7f4a_7c15u64);
    Rng((seed ^ salt) | 1)
}

/// Whether the error is a `JMESPathError` (the package's own classes).
fn jmespath_error(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::ParseError
            | ErrorKind::IncompleteExpressionError
            | ErrorKind::LexerError
            | ErrorKind::ArityError
            | ErrorKind::VariadictArityError
            | ErrorKind::JMESPathTypeError
            | ErrorKind::EmptyExpressionError
            | ErrorKind::UnknownFunctionError
    )
}

#[test]
fn lexer_api() {
    let mut r = rng(1);
    for _ in 0..examples() {
        let expr = r.text();
        let chars: Vec<char> = expr.chars().collect();
        match tokenize(&expr) {
            Err(e) if e.kind == ErrorKind::EmptyExpressionError => {}
            Err(e) if e.kind == ErrorKind::LexerError => {
                let pos = e.lex_position.expect("a LexerError has a position");
                assert!(pos < chars.len(), "{expr:?}: position {pos}");
                let first = e.token_value.as_deref().and_then(|v| v.chars().next());
                assert_eq!(
                    Some(chars[pos]),
                    first,
                    "Lex position does not match first token char.\nExpression: {expr:?}"
                );
            }
            Err(e) => panic!("Non JMESPathError raised for {expr:?}: {}", e.message),
            Ok(tokens) => {
                let starts: Vec<usize> = tokens.iter().map(|t| t.start).collect();
                let mut sorted = starts.clone();
                sorted.sort_unstable();
                sorted.dedup();
                assert_eq!(sorted, starts, "{expr:?}: unique, increasing starts");
                assert_eq!(tokens.last().map(|t| t.kind), Some("eof"));
            }
        }
    }
}

#[test]
fn parser_api_from_str() {
    let mut r = rng(2);
    for _ in 0..examples() {
        let expr = r.text();
        if tokenize(&expr).is_err() {
            continue;
        }
        match Parser::new().parse(&expr) {
            Ok(parsed) => {
                let Value::Dict(ast) = parsed.parsed_value() else {
                    panic!("{expr:?}: the AST is not a dict")
                };
                assert!(ast.contains_key("type"), "{expr:?}");
                assert!(
                    matches!(ast.get("children"), Some(Value::List(_))),
                    "{expr:?}"
                );
            }
            Err(e) if jmespath_error(e.kind) => {}
            Err(e) => panic!("Non JMESPathError raised for {expr:?}: {}", e.message),
        }
    }
}

#[test]
fn search_api() {
    let mut r = rng(3);
    for _ in 0..examples() {
        let expr = r.text();
        let data = r.json(3);
        let Ok(parsed) = Parser::new().parse(&expr) else {
            continue;
        };
        if let Err(e) = parsed.search(&data, None) {
            assert!(
                jmespath_error(e.kind),
                "Non JMESPathError raised for {expr:?} on {data:?}: {}: {}",
                e.class(),
                e.message
            );
        }
    }
}

#[test]
fn abs() {
    let mut r = rng(4);
    for _ in 0..examples() {
        let arg = r.number();
        let result = call_function("abs", std::slice::from_ref(&arg)).unwrap();
        assert!(
            py_compare(&result, &Value::int(0), Op::Ge).unwrap(),
            "{arg:?}"
        );
    }
}

#[test]
fn avg() {
    let mut r = rng(5);
    for _ in 0..examples() {
        let arg = Value::list((0..r.below(5)).map(|_| r.number()).collect());
        let result = call_function("avg", std::slice::from_ref(&arg)).unwrap();
        assert!(
            matches!(result, Value::Null) || result.is_number(),
            "{arg:?}"
        );
    }
}

#[test]
fn not_null() {
    let mut r = rng(6);
    for _ in 0..examples() {
        let arg: Vec<Value> = (0..1 + r.below(4))
            .map(|_| match r.below(4) {
                0 => Value::Float(f64::from_bits(r.next())),
                1 => Value::Bool(r.below(2) == 0),
                2 => Value::Str(r.text()),
                _ => Value::Null,
            })
            .collect();
        let result = call_function("not_null", &arg).unwrap();
        // `result in arg`: the result is one of the objects, which `in` finds by identity even
        // for a NaN.
        let found = arg.iter().any(|a| {
            py_eq(a, &result)
                || matches!((a, &result), (Value::Float(x), Value::Float(y)) if x.to_bits() == y.to_bits())
        });
        assert!(matches!(result, Value::Null) || found, "{arg:?}");
    }
}

#[test]
fn to_number() {
    let mut r = rng(7);
    for _ in 0..examples() {
        let arg = r.json(3);
        let result = call_function("to_number", std::slice::from_ref(&arg)).unwrap();
        assert!(
            matches!(result, Value::Null) || result.is_number(),
            "{arg:?}"
        );
    }
}
