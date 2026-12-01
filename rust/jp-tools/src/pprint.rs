//! `pprint.pformat(obj)` of Python 3.12 with its defaults: width 80, indent 1, sorted dicts.

use jmespath_rs::port::api::{Value, py_repr, py_repr_sorted};

fn str_repr(text: &str) -> String {
    py_repr(&Value::Str(text.to_string()))
}

fn repr(value: &Value, _sorted: bool) -> String {
    py_repr_sorted(value)
}

const WIDTH: usize = 80;

fn len(s: &str) -> usize {
    jmespath_rs::port::surrogate::len(s)
}

/// `pprint.pformat(value)`.
pub fn pformat(value: &Value) -> String {
    let mut out = String::new();
    format(&mut out, value, 0, 0, 0);
    out
}

fn format(out: &mut String, object: &Value, indent: usize, allowance: usize, level: usize) {
    let rep = repr(object, true);
    let max_width = WIDTH as isize - indent as isize - allowance as isize;
    if len(&rep) as isize > max_width {
        match object {
            Value::Dict(_) => return pprint_dict(out, object, indent, allowance, level + 1),
            Value::List(_) => return pprint_list(out, object, indent, allowance, level + 1),
            Value::Str(s) => return pprint_str(out, s, indent, allowance, level + 1),
            _ => {}
        }
    }
    out.push_str(&rep);
}

fn pprint_dict(out: &mut String, object: &Value, indent: usize, allowance: usize, level: usize) {
    out.push('{');
    if let Value::Dict(map) = object
        && !map.is_empty()
    {
        let mut items: Vec<(&String, &Value)> = map.iter().collect();
        items.sort_by(|a, b| jmespath_rs::port::surrogate::cmp(a.0, b.0));
        let indent = indent + 1;
        let allowance = allowance + 1;
        let delim = format!(",\n{}", " ".repeat(indent));
        let last_index = items.len() - 1;
        for (i, (key, ent)) in items.into_iter().enumerate() {
            let last = i == last_index;
            let rep = str_repr(key);
            out.push_str(&rep);
            out.push_str(": ");
            format(
                out,
                ent,
                indent + len(&rep) + 2,
                if last { allowance } else { 1 },
                level,
            );
            if !last {
                out.push_str(&delim);
            }
        }
    }
    out.push('}');
}

fn pprint_list(out: &mut String, object: &Value, indent: usize, allowance: usize, level: usize) {
    out.push('[');
    if let Value::List(items) = object {
        let indent = indent + 1;
        let allowance = allowance + 1;
        let delim = format!(",\n{}", " ".repeat(indent));
        let last_index = items.len().saturating_sub(1);
        for (i, ent) in items.iter().enumerate() {
            if i > 0 {
                out.push_str(&delim);
            }
            let last = i == last_index;
            format(out, ent, indent, if last { allowance } else { 1 }, level);
        }
    }
    out.push(']');
}

/// `str.splitlines(True)`.
fn split_lines(s: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        current.push(c);
        let is_break = matches!(
            c,
            '\n' | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                current.push('\n');
                chars.next();
            }
            lines.push(std::mem::take(&mut current));
        } else if is_break {
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// `re.findall(r'\S*\s*', line)` without the final empty match.
fn word_parts(line: &str) -> Vec<String> {
    let is_space = |c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c);
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_space = false;
    for c in line.chars() {
        let space = is_space(c);
        if !space && in_space {
            parts.push(std::mem::take(&mut current));
            in_space = false;
        }
        if space {
            in_space = true;
        }
        current.push(c);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn pprint_str(out: &mut String, object: &str, indent: usize, allowance: usize, level: usize) {
    if object.is_empty() {
        out.push_str(&str_repr(object));
        return;
    }
    let (indent, allowance) = if level == 1 {
        (indent + 1, allowance + 1)
    } else {
        (indent, allowance)
    };
    let max_width = WIDTH as isize - indent as isize;
    let mut max_width1 = max_width;
    let lines = split_lines(object);
    let mut chunks: Vec<String> = Vec::new();
    let mut rep = String::new();
    for (i, line) in lines.iter().enumerate() {
        rep = str_repr(line);
        if i == lines.len() - 1 {
            max_width1 -= allowance as isize;
        }
        if len(&rep) as isize <= max_width1 {
            chunks.push(rep.clone());
        } else {
            let parts = word_parts(line);
            let mut max_width2 = max_width;
            let mut current = String::new();
            for (j, part) in parts.iter().enumerate() {
                let candidate = format!("{current}{part}");
                if j == parts.len() - 1 && i == lines.len() - 1 {
                    max_width2 -= allowance as isize;
                }
                if len(&str_repr(&candidate)) as isize > max_width2 {
                    if !current.is_empty() {
                        chunks.push(str_repr(&current));
                    }
                    current = part.clone();
                } else {
                    current = candidate;
                }
            }
            if !current.is_empty() {
                chunks.push(str_repr(&current));
            }
        }
    }
    if chunks.len() == 1 {
        out.push_str(&rep);
        return;
    }
    if level == 1 {
        out.push('(');
    }
    for (i, chunk) in chunks.iter().enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str(&" ".repeat(indent));
        }
        out.push_str(chunk);
    }
    if level == 1 {
        out.push(')');
    }
}
