//! `jmespath/lexer.py`: the expression as tokens, positions counted in characters.

use std::str::FromStr;

use num_bigint::BigInt;

use super::errors::{Error, Kind};
use super::json;
use super::surrogate;
use super::value::Value;

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: &'static str,
    pub value: Value,
    pub start: usize,
    pub end: usize,
}

/// A `LexerError` before the parser fills in the expression.
pub struct LexError {
    pub position: usize,
    /// `lexer_value`: what the original names as the bad token.
    pub value: String,
    pub message: String,
}

pub enum Failure {
    Empty,
    Lex(LexError),
}

/// `str.isspace()` for one character, as `str.lstrip()` reads it.
pub fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

struct Lexer<'a> {
    /// One `char` per code point (U+FFFD for a lone surrogate), for the lexer's decisions.
    chars: &'a [char],
    /// The code points, for the text it keeps.
    points: &'a [u32],
    position: usize,
    current: Option<char>,
}

fn simple(c: char) -> Option<&'static str> {
    Some(match c {
        '.' => "dot",
        '*' => "star",
        ']' => "rbracket",
        ',' => "comma",
        ':' => "colon",
        '@' => "current",
        '(' => "lparen",
        ')' => "rparen",
        '{' => "lbrace",
        '}' => "rbrace",
        _ => return None,
    })
}

fn start_identifier(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn valid_identifier(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn str_token(kind: &'static str, value: &str, start: usize, end: usize) -> Token {
    Token {
        kind,
        value: Value::Str(value.to_string()),
        start,
        end,
    }
}

fn lex_error(position: usize, value: String, message: String) -> Failure {
    Failure::Lex(LexError {
        position,
        value,
        message,
    })
}

impl Lexer<'_> {
    fn next(&mut self) -> Option<char> {
        if self.position + 1 >= self.chars.len() {
            self.current = None;
        } else {
            self.position += 1;
            self.current = Some(self.chars[self.position]);
        }
        self.current
    }

    fn consume_number(&mut self) -> String {
        let mut buff = String::new();
        if let Some(c) = self.current {
            buff.push(c);
        }
        while let Some(c) = self.next() {
            if !c.is_ascii_digit() {
                break;
            }
            buff.push(c);
        }
        buff
    }

    fn consume_until(&mut self, delimiter: char) -> Result<String, Failure> {
        let start = self.position;
        let mut buff = String::new();
        self.next();
        while self.current != Some(delimiter) {
            if self.current == Some('\\') {
                buff.push('\\');
                self.next();
            }
            if self.current.is_none() {
                let rest = surrogate::encode(&self.points[start..]);
                return Err(lex_error(
                    start,
                    rest,
                    format!("Unclosed {delimiter} delimiter"),
                ));
            };
            surrogate::push(&mut buff, self.points[self.position]);
            self.next();
        }
        self.next();
        Ok(buff)
    }

    fn consume_literal(&mut self) -> Result<Token, Failure> {
        let start = self.position;
        let lexeme = self.consume_until('`')?.replace("\\`", "`");
        let value = match json::loads(&lexeme) {
            Ok(v) => v,
            Err(_) => {
                let quoted = format!("\"{}\"", lexeme.trim_start_matches(py_isspace));
                match json::loads(&quoted) {
                    Ok(v) => v,
                    Err(_) => {
                        let rest = surrogate::encode(&self.points[start..]);
                        return Err(lex_error(start, rest, format!("Bad token {lexeme}")));
                    }
                }
            }
        };
        Ok(Token {
            kind: "literal",
            value,
            start,
            end: self.position - start,
        })
    }

    fn consume_quoted_identifier(&mut self) -> Result<Token, Failure> {
        let start = self.position;
        let lexeme = format!("\"{}\"", self.consume_until('"')?);
        let token_len = self.position - start;
        match json::loads(&lexeme) {
            Ok(value) => Ok(Token {
                kind: "quoted_identifier",
                value,
                start,
                end: token_len,
            }),
            Err(e) => {
                let message = e.message.split(':').next().unwrap_or("").to_string();
                Err(lex_error(start, lexeme, message))
            }
        }
    }

    fn consume_raw_string_literal(&mut self) -> Result<Token, Failure> {
        let start = self.position;
        let lexeme = self.consume_until('\'')?.replace("\\'", "'");
        Ok(Token {
            kind: "literal",
            value: Value::Str(lexeme),
            start,
            end: self.position - start,
        })
    }

    fn match_or_else(
        &mut self,
        expected: char,
        match_type: &'static str,
        else_type: &'static str,
    ) -> Token {
        let start = self.position;
        let current = self.current.unwrap_or_default();
        let next = self.next();
        if next == Some(expected) {
            self.next();
            return str_token(
                match_type,
                &format!("{current}{expected}"),
                start,
                start + 1,
            );
        }
        str_token(else_type, &current.to_string(), start, start)
    }
}

/// `Lexer().tokenize(expression)`, collected.
pub fn tokenize(expression: &str) -> Result<Vec<Token>, Failure> {
    if expression.is_empty() {
        return Err(Failure::Empty);
    }
    let (chars, points) = surrogate::split(expression);
    let length = chars.len();
    let mut lx = Lexer {
        chars: &chars,
        points: &points,
        position: 0,
        current: Some(chars[0]),
    };
    let mut tokens = Vec::new();
    while let Some(c) = lx.current {
        if let Some(kind) = simple(c) {
            tokens.push(str_token(
                kind,
                &c.to_string(),
                lx.position,
                lx.position + 1,
            ));
            lx.next();
        } else if start_identifier(c) {
            let start = lx.position;
            let mut buff = c.to_string();
            while let Some(n) = lx.next() {
                if !valid_identifier(n) {
                    break;
                }
                buff.push(n);
            }
            let end = start + buff.chars().count();
            tokens.push(str_token("unquoted_identifier", &buff, start, end));
        } else if matches!(c, ' ' | '\t' | '\n' | '\r') {
            lx.next();
        } else if c == '[' {
            let start = lx.position;
            match lx.next() {
                Some(']') => {
                    lx.next();
                    tokens.push(str_token("flatten", "[]", start, start + 2));
                }
                Some('?') => {
                    lx.next();
                    tokens.push(str_token("filter", "[?", start, start + 2));
                }
                _ => tokens.push(str_token("lbracket", "[", start, start + 1)),
            }
        } else if c == '\'' {
            tokens.push(lx.consume_raw_string_literal()?);
        } else if c == '|' {
            tokens.push(lx.match_or_else('|', "or", "pipe"));
        } else if c == '&' {
            tokens.push(lx.match_or_else('&', "and", "expref"));
        } else if c == '`' {
            tokens.push(lx.consume_literal()?);
        } else if c.is_ascii_digit() || c == '-' {
            let start = lx.position;
            let buff = lx.consume_number();
            if c == '-' && buff.chars().count() == 1 {
                return Err(lex_error(
                    start,
                    buff.clone(),
                    format!("Unknown token '{buff}'"),
                ));
            }
            // INFALLIBLE: `buff` is an optional `-` and one or more ASCII digits.
            let n = BigInt::from_str(&buff).unwrap_or_default();
            let end = start + buff.chars().count();
            tokens.push(Token {
                kind: "number",
                value: Value::Int(n),
                start,
                end,
            });
        } else if c == '"' {
            tokens.push(lx.consume_quoted_identifier()?);
        } else if c == '<' {
            tokens.push(lx.match_or_else('=', "lte", "lt"));
        } else if c == '>' {
            tokens.push(lx.match_or_else('=', "gte", "gt"));
        } else if c == '!' {
            tokens.push(lx.match_or_else('=', "ne", "not"));
        } else if c == '=' {
            if lx.next() == Some('=') {
                tokens.push(str_token("eq", "==", lx.position - 1, lx.position));
                lx.next();
            } else {
                let position = if lx.current.is_none() {
                    lx.position
                } else {
                    lx.position - 1
                };
                return Err(lex_error(position, "=".into(), "Unknown token '='".into()));
            }
        } else {
            let c = surrogate::encode(&points[lx.position..=lx.position]);
            return Err(lex_error(
                lx.position,
                c.clone(),
                format!("Unknown token {c}"),
            ));
        }
    }
    tokens.push(str_token("eof", "", length, length));
    Ok(tokens)
}

/// `str(LexerError)` once the parser has set the expression.
pub fn lexer_error(e: &LexError, expression: &str) -> Error {
    let underline = format!("{}^", " ".repeat(e.position));
    let mut error = Error::new(
        Kind::LexerError,
        format!(
            "Bad jmespath expression: {}:\n{}\n{}",
            e.message, expression, underline
        ),
    );
    error.lex_position = Some(e.position);
    error.token_value = Some(e.value.clone());
    error
}
