//! `tests/test_lexer.py`, ported.

use jmespath_rs::port::api::{ErrorKind, Token, Value, tokenize};
use jmespath_rs::port::value::py_eq;

fn s(text: &str) -> Value {
    Value::Str(text.to_string())
}

/// The tokens' type and value, the trailing `eof` checked and dropped.
fn assert_tokens(actual: &[Token], expected: &[(&str, Value)]) {
    let last = actual.last().expect("at least the eof token");
    assert_eq!(last.kind, "eof");
    let stripped = &actual[..actual.len() - 1];
    assert_eq!(stripped.len(), expected.len(), "{stripped:?}");
    for (token, (kind, value)) in stripped.iter().zip(expected) {
        assert_eq!(token.kind, *kind, "{token:?}");
        assert!(py_eq(&token.value, value), "{token:?} != {value:?}");
    }
}

fn positions(tokens: &[Token]) -> Vec<(&str, usize, usize)> {
    tokens.iter().map(|t| (t.kind, t.start, t.end)).collect()
}

#[test]
fn empty_string() {
    assert_eq!(
        tokenize("").unwrap_err().kind,
        ErrorKind::EmptyExpressionError
    );
}

#[test]
fn field() {
    assert_tokens(
        &tokenize("foo").unwrap(),
        &[("unquoted_identifier", s("foo"))],
    );
}

#[test]
fn number() {
    assert_tokens(&tokenize("24").unwrap(), &[("number", Value::int(24))]);
}

#[test]
fn negative_number() {
    assert_tokens(&tokenize("-24").unwrap(), &[("number", Value::int(-24))]);
}

#[test]
fn quoted_identifier() {
    assert_tokens(
        &tokenize("\"foobar\"").unwrap(),
        &[("quoted_identifier", s("foobar"))],
    );
}

#[test]
fn json_escaped_value() {
    assert_tokens(
        &tokenize("\"\u{2713}\"").unwrap(),
        &[("quoted_identifier", s("\u{2713}"))],
    );
}

#[test]
fn number_expressions() {
    assert_tokens(
        &tokenize("foo.bar.baz").unwrap(),
        &[
            ("unquoted_identifier", s("foo")),
            ("dot", s(".")),
            ("unquoted_identifier", s("bar")),
            ("dot", s(".")),
            ("unquoted_identifier", s("baz")),
        ],
    );
}

#[test]
fn space_separated() {
    assert_tokens(
        &tokenize("foo.bar[*].baz | a || b").unwrap(),
        &[
            ("unquoted_identifier", s("foo")),
            ("dot", s(".")),
            ("unquoted_identifier", s("bar")),
            ("lbracket", s("[")),
            ("star", s("*")),
            ("rbracket", s("]")),
            ("dot", s(".")),
            ("unquoted_identifier", s("baz")),
            ("pipe", s("|")),
            ("unquoted_identifier", s("a")),
            ("or", s("||")),
            ("unquoted_identifier", s("b")),
        ],
    );
}

#[test]
fn literal() {
    assert_tokens(
        &tokenize("`[0, 1]`").unwrap(),
        &[("literal", Value::list(vec![Value::int(0), Value::int(1)]))],
    );
}

#[test]
fn literal_string() {
    assert_tokens(&tokenize("`foobar`").unwrap(), &[("literal", s("foobar"))]);
}

#[test]
fn literal_number() {
    assert_tokens(&tokenize("`2`").unwrap(), &[("literal", Value::int(2))]);
}

#[test]
fn literal_with_invalid_json() {
    assert_eq!(
        tokenize("`foo\"bar`").unwrap_err().kind,
        ErrorKind::LexerError
    );
}

#[test]
fn literal_with_empty_string() {
    assert_tokens(&tokenize("``").unwrap(), &[("literal", s(""))]);
}

#[test]
fn position_information() {
    let tokens = tokenize("foo").unwrap();
    assert_eq!(
        positions(&tokens),
        [("unquoted_identifier", 0, 3), ("eof", 3, 3)]
    );
    assert!(py_eq(&tokens[0].value, &s("foo")));
    assert!(py_eq(&tokens[1].value, &s("")));
}

#[test]
fn position_multiple_tokens() {
    let tokens = tokenize("foo.bar").unwrap();
    assert_eq!(
        positions(&tokens),
        [
            ("unquoted_identifier", 0, 3),
            ("dot", 3, 4),
            ("unquoted_identifier", 4, 7),
            ("eof", 7, 7),
        ]
    );
}

#[test]
fn adds_quotes_when_invalid_json() {
    let tokens = tokenize("`{{}`").unwrap();
    assert_eq!(positions(&tokens), [("literal", 0, 4), ("eof", 5, 5)]);
    assert!(py_eq(&tokens[0].value, &s("{{}")));
}

#[test]
fn unknown_character() {
    assert_eq!(tokenize("foo[0^]").unwrap_err().kind, ErrorKind::LexerError);
}

#[test]
fn bad_first_character() {
    assert_eq!(tokenize("^foo[0]").unwrap_err().kind, ErrorKind::LexerError);
}

#[test]
fn unknown_character_with_identifier() {
    let error = tokenize("foo-bar").unwrap_err();
    assert_eq!(error.kind, ErrorKind::LexerError);
    assert!(error.message.contains("Unknown token"), "{}", error.message);
}
