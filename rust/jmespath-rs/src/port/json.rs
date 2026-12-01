//! Python's `json.loads` and `json.dumps`, with CPython's error messages and number forms.

use std::fmt::Write as _;
use std::str::FromStr;

use num_bigint::BigInt;

use super::errors::{Error, Kind};
use super::fmt::{EXPREF_REPR, float_repr};
use super::value::{Dict, Value};

fn decode_error(msg: &str, doc: &[char], pos: usize) -> Error {
    let before = &doc[..pos.min(doc.len())];
    let line = before.iter().filter(|c| **c == '\n').count() + 1;
    let col = match before.iter().rposition(|c| *c == '\n') {
        Some(nl) => pos - nl,
        None => pos + 1,
    };
    Error::new(
        Kind::JSONDecodeError,
        format!("{msg}: line {line} column {col} (char {pos})"),
    )
}

fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

struct Scanner<'a> {
    /// One `char` per code point (U+FFFD for a lone surrogate), for the scanner's decisions.
    s: &'a [char],
    /// The code points, for the strings it builds.
    p: &'a [u32],
}

enum Scan {
    Value(Value, usize),
    /// `StopIteration(idx)`: nothing that starts a value at `idx`.
    Stop(usize),
}

impl Scanner<'_> {
    fn at(&self, i: usize) -> Option<char> {
        self.s.get(i).copied()
    }

    fn skip_ws(&self, mut i: usize) -> usize {
        while self.at(i).is_some_and(is_ws) {
            i += 1;
        }
        i
    }

    fn starts(&self, i: usize, word: &str) -> bool {
        let w: Vec<char> = word.chars().collect();
        self.s.get(i..i + w.len()) == Some(&w[..])
    }

    fn scan_once(&self, idx: usize) -> Result<Scan, Error> {
        let Some(c) = self.at(idx) else {
            return Ok(Scan::Stop(idx));
        };
        match c {
            '"' => {
                let (s, end) = self.scan_string(idx + 1)?;
                return Ok(Scan::Value(Value::Str(s), end));
            }
            '{' => return self.object(idx + 1),
            '[' => return self.array(idx + 1),
            'n' if self.starts(idx, "null") => return Ok(Scan::Value(Value::Null, idx + 4)),
            't' if self.starts(idx, "true") => return Ok(Scan::Value(Value::Bool(true), idx + 4)),
            'f' if self.starts(idx, "false") => {
                return Ok(Scan::Value(Value::Bool(false), idx + 5));
            }
            _ => {}
        }
        if let Some((value, end)) = self.number(idx) {
            return Ok(Scan::Value(value, end));
        }
        if c == 'N' && self.starts(idx, "NaN") {
            return Ok(Scan::Value(Value::Float(f64::NAN), idx + 3));
        }
        if c == 'I' && self.starts(idx, "Infinity") {
            return Ok(Scan::Value(Value::Float(f64::INFINITY), idx + 8));
        }
        if c == '-' && self.starts(idx, "-Infinity") {
            return Ok(Scan::Value(Value::Float(f64::NEG_INFINITY), idx + 9));
        }
        Ok(Scan::Stop(idx))
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?`, ASCII digits as the C scanner reads.
    fn number(&self, idx: usize) -> Option<(Value, usize)> {
        let digit = |i: usize| self.at(i).is_some_and(|c| c.is_ascii_digit());
        let mut i = idx;
        if self.at(i) == Some('-') {
            i += 1;
        }
        match self.at(i) {
            Some('0') => i += 1,
            Some('1'..='9') => {
                while digit(i) {
                    i += 1;
                }
            }
            _ => return None,
        }
        let int_end = i;
        let mut is_float = false;
        if self.at(i) == Some('.') && digit(i + 1) {
            i += 2;
            while digit(i) {
                i += 1;
            }
            is_float = true;
        }
        if matches!(self.at(i), Some('e' | 'E')) {
            let mut j = i + 1;
            if matches!(self.at(j), Some('-' | '+')) {
                j += 1;
            }
            if digit(j) {
                while digit(j) {
                    j += 1;
                }
                i = j;
                is_float = true;
            }
        }
        let text: String = self.s[idx..i].iter().collect();
        if is_float {
            let x = f64::from_str(&text).ok()?;
            Some((Value::Float(x), i))
        } else {
            let n = BigInt::from_str(&self.s[idx..int_end].iter().collect::<String>()).ok()?;
            Some((Value::Int(n), i))
        }
    }

    fn scan_string(&self, mut end: usize) -> Result<(String, usize), Error> {
        let begin = end - 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.at(end) else {
                return Err(decode_error(
                    "Unterminated string starting at",
                    self.s,
                    begin,
                ));
            };
            match c {
                '"' => return Ok((out, end + 1)),
                '\\' => {
                    let Some(esc) = self.at(end + 1) else {
                        return Err(decode_error(
                            "Unterminated string starting at",
                            self.s,
                            begin,
                        ));
                    };
                    let simple = match esc {
                        '"' => Some('"'),
                        '\\' => Some('\\'),
                        '/' => Some('/'),
                        'b' => Some('\u{8}'),
                        'f' => Some('\u{c}'),
                        'n' => Some('\n'),
                        'r' => Some('\r'),
                        't' => Some('\t'),
                        _ => None,
                    };
                    if let Some(ch) = simple {
                        out.push(ch);
                        end += 2;
                    } else if esc == 'u' {
                        let mut uni = self.hex4(end + 1)?;
                        end += 6;
                        if (0xd800..=0xdbff).contains(&uni)
                            && self.at(end) == Some('\\')
                            && self.at(end + 1) == Some('u')
                        {
                            let uni2 = self.hex4(end + 1)?;
                            if (0xdc00..=0xdfff).contains(&uni2) {
                                uni = 0x10000 + (((uni - 0xd800) << 10) | (uni2 - 0xdc00));
                                end += 6;
                            }
                        }
                        super::surrogate::push(&mut out, uni);
                    } else {
                        return Err(decode_error("Invalid \\escape", self.s, end));
                    }
                }
                c if (c as u32) < 0x20 => {
                    return Err(decode_error("Invalid control character at", self.s, end));
                }
                _ => {
                    super::surrogate::push(&mut out, self.p[end]);
                    end += 1;
                }
            }
        }
    }

    /// The four hex digits after the `u` at `pos`.
    fn hex4(&self, pos: usize) -> Result<u32, Error> {
        let esc = self.s.get(pos + 1..pos + 5);
        if let Some(esc) = esc
            && esc.iter().all(char::is_ascii_hexdigit)
        {
            let text: String = esc.iter().collect();
            if let Ok(v) = u32::from_str_radix(&text, 16) {
                return Ok(v);
            }
        }
        Err(decode_error("Invalid \\uXXXX escape", self.s, pos))
    }

    fn object(&self, mut end: usize) -> Result<Scan, Error> {
        let mut pairs = Dict::new();
        let mut next = self.at(end);
        if next != Some('"') {
            if next.is_some_and(is_ws) {
                end = self.skip_ws(end);
                next = self.at(end);
            }
            if next == Some('}') {
                return Ok(Scan::Value(Value::dict(pairs), end + 1));
            } else if next != Some('"') {
                return Err(decode_error(
                    "Expecting property name enclosed in double quotes",
                    self.s,
                    end,
                ));
            }
        }
        end += 1;
        loop {
            let (key, after) = self.scan_string(end)?;
            end = after;
            if self.at(end) != Some(':') {
                end = self.skip_ws(end);
                if self.at(end) != Some(':') {
                    return Err(decode_error("Expecting ':' delimiter", self.s, end));
                }
            }
            end = self.skip_ws(end + 1);
            let value = match self.scan_once(end)? {
                Scan::Value(v, e) => {
                    end = e;
                    v
                }
                Scan::Stop(at) => return Err(decode_error("Expecting value", self.s, at)),
            };
            pairs.insert(key, value);
            end = self.skip_ws(end);
            let next = self.at(end);
            end += 1;
            match next {
                Some('}') => break,
                Some(',') => {}
                _ => return Err(decode_error("Expecting ',' delimiter", self.s, end - 1)),
            }
            end = self.skip_ws(end);
            let next = self.at(end);
            end += 1;
            if next != Some('"') {
                return Err(decode_error(
                    "Expecting property name enclosed in double quotes",
                    self.s,
                    end - 1,
                ));
            }
        }
        Ok(Scan::Value(Value::dict(pairs), end))
    }

    fn array(&self, mut end: usize) -> Result<Scan, Error> {
        let mut values = Vec::new();
        end = self.skip_ws(end);
        if self.at(end) == Some(']') {
            return Ok(Scan::Value(Value::list(values), end + 1));
        }
        loop {
            match self.scan_once(end)? {
                Scan::Value(v, e) => {
                    values.push(v);
                    end = e;
                }
                Scan::Stop(at) => return Err(decode_error("Expecting value", self.s, at)),
            }
            end = self.skip_ws(end);
            let next = self.at(end);
            end += 1;
            match next {
                Some(']') => break,
                Some(',') => {}
                _ => return Err(decode_error("Expecting ',' delimiter", self.s, end - 1)),
            }
            end = self.skip_ws(end);
        }
        Ok(Scan::Value(Value::list(values), end))
    }
}

/// `json.loads(text)`.
pub fn loads(text: &str) -> Result<Value, Error> {
    let (chars, points) = super::surrogate::split(text);
    if chars.first() == Some(&'\u{feff}') {
        return Err(decode_error(
            "Unexpected UTF-8 BOM (decode using utf-8-sig)",
            &chars,
            0,
        ));
    }
    let scanner = Scanner {
        s: &chars,
        p: &points,
    };
    let start = scanner.skip_ws(0);
    match scanner.scan_once(start)? {
        Scan::Stop(at) => Err(decode_error("Expecting value", &chars, at)),
        Scan::Value(v, end) => {
            let end = scanner.skip_ws(end);
            if end != chars.len() {
                return Err(decode_error("Extra data", &chars, end));
            }
            Ok(v)
        }
    }
}

fn float_json(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else {
        float_repr(x)
    }
}

fn not_serializable(v: &Value) -> Error {
    Error::type_error(format!(
        "Object of type {} is not JSON serializable",
        v.type_name()
    ))
}

/// `json.dumps(value, indent=4, ensure_ascii=False)`.
pub fn dumps_pretty(v: &Value) -> Result<String, Error> {
    let mut out = String::new();
    pretty(&mut out, v, 0)?;
    Ok(out)
}

fn pretty_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn newline(out: &mut String, level: usize) {
    out.push('\n');
    out.extend(std::iter::repeat_n(' ', 4 * level));
}

fn pretty(out: &mut String, v: &Value, level: usize) -> Result<(), Error> {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Float(f) => out.push_str(&float_json(*f)),
        Value::Str(s) => pretty_str(out, s),
        Value::List(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, level + 1);
                pretty(out, item, level + 1)?;
            }
            newline(out, level);
            out.push(']');
        }
        Value::Dict(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push('{');
            for (i, (k, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, level + 1);
                pretty_str(out, k);
                out.push_str(": ");
                pretty(out, item, level + 1)?;
            }
            newline(out, level);
            out.push('}');
        }
        Value::Expref(_) | Value::Foreign(_) => return Err(not_serializable(v)),
    }
    Ok(())
}

/// `json.dumps(value, separators=(',', ':'), default=str)`: ASCII only, compact.
pub fn dumps_compact(v: &Value) -> String {
    let mut out = String::new();
    compact(&mut out, v);
    out
}

/// `json.dumps(value)` with its defaults: `ensure_ascii=True`, separators `', '` and `': '`.
pub fn dumps_default(v: &Value) -> Result<String, Error> {
    let mut out = String::new();
    default(&mut out, v)?;
    Ok(out)
}

fn default(out: &mut String, v: &Value) -> Result<(), Error> {
    match v {
        Value::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                default(out, item)?;
            }
            out.push(']');
        }
        Value::Dict(map) => {
            out.push('{');
            for (i, (k, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                ascii_str(out, k);
                out.push_str(": ");
                default(out, item)?;
            }
            out.push('}');
        }
        Value::Expref(_) | Value::Foreign(_) => return Err(not_serializable(v)),
        other => compact(out, other),
    }
    Ok(())
}

fn ascii_str(out: &mut String, s: &str) {
    out.push('"');
    for cp in super::surrogate::points(s) {
        let Some(c) = char::from_u32(cp) else {
            let _ = write!(out, "\\u{cp:04x}");
            continue;
        };
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' => out.push(c),
            c => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
}

fn compact(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Float(f) => out.push_str(&float_json(*f)),
        Value::Str(s) => ascii_str(out, s),
        Value::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                compact(out, item);
            }
            out.push(']');
        }
        Value::Dict(map) => {
            out.push('{');
            for (i, (k, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                ascii_str(out, k);
                out.push(':');
                compact(out, item);
            }
            out.push('}');
        }
        // `default=str`: the object's `str()`, written as a JSON string.
        Value::Expref(_) => ascii_str(out, EXPREF_REPR),
        // `default=str`.
        Value::Foreign(f) => ascii_str(out, &f.str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(text: &str) -> String {
        loads(text)
            .map(|_| String::new())
            .unwrap_or_else(|e| e.message)
    }

    #[test]
    fn decode_errors_match_cpython() {
        assert_eq!(err(""), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(
            err("{bad"),
            "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"
        );
        assert_eq!(
            err("{\"a\" 1}"),
            "Expecting ':' delimiter: line 1 column 6 (char 5)"
        );
        assert_eq!(
            err("{\"a\": 1 \"b\"}"),
            "Expecting ',' delimiter: line 1 column 9 (char 8)"
        );
        assert_eq!(err("[1,"), "Expecting value: line 1 column 4 (char 3)");
        assert_eq!(
            err("\"abc"),
            "Unterminated string starting at: line 1 column 1 (char 0)"
        );
        assert_eq!(
            err("\"a\u{1}\""),
            "Invalid control character at: line 1 column 3 (char 2)"
        );
        assert_eq!(err("\"\\x\""), "Invalid \\escape: line 1 column 2 (char 1)");
        assert_eq!(
            err("\"\\u12\""),
            "Invalid \\uXXXX escape: line 1 column 3 (char 2)"
        );
        assert_eq!(err("{\"a\": 1} 2"), "Extra data: line 1 column 10 (char 9)");
        assert_eq!(err("01"), "Extra data: line 1 column 2 (char 1)");
        assert_eq!(
            err("{\"a\":1,}"),
            "Expecting property name enclosed in double quotes: line 1 column 8 (char 7)"
        );
        assert_eq!(err("\n\n  x"), "Expecting value: line 3 column 3 (char 4)");
    }
}
