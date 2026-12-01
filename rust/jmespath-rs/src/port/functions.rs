//! `jmespath/functions.py`: the built-in functions, their signatures and type checks.

use std::str::FromStr;

use num_bigint::BigInt;
use num_traits::{FromPrimitive, Signed, ToPrimitive};
use unicode_general_category::{GeneralCategory, get_general_category};

use super::errors::{Error, Kind};
use super::fmt::{float_repr, str_list_repr, str_of};
use super::interp::Interpreter;
use super::json;
use super::lexer::py_isspace;
use super::value::{Dict, Op, Value, py_add, py_compare, py_contains};

struct Sig {
    params: &'static [&'static [&'static str]],
    variadic: bool,
}

const NUMBER: &[&str] = &["number"];
const ANY: &[&str] = &[];

fn signature(name: &str) -> Option<Sig> {
    let (params, variadic): (&'static [&'static [&'static str]], bool) = match name {
        "abs" | "ceil" | "floor" => (&[NUMBER], false),
        "avg" | "sum" => (&[&["array-number"]], false),
        "not_null" => (&[ANY], true),
        "to_array" | "to_string" | "to_number" | "type" => (&[ANY], false),
        "contains" => (&[&["array", "string"], ANY], false),
        "length" => (&[&["string", "array", "object"]], false),
        "ends_with" | "starts_with" => (&[&["string"], &["string"]], false),
        "reverse" => (&[&["array", "string"]], false),
        "join" => (&[&["string"], &["array-string"]], false),
        "map" => (&[&["expref"], &["array"]], false),
        "max" | "min" => (&[&["array-number", "array-string"]], false),
        "merge" => (&[&["object"]], true),
        "sort" => (&[&["array-string", "array-number"]], false),
        "keys" | "values" => (&[&["object"]], false),
        "sort_by" | "min_by" | "max_by" => (&[&["array"], &["expref"]], false),
        _ => return None,
    };
    Some(Sig { params, variadic })
}

/// `REVERSE_TYPES_MAP`: the Python type names a JMESPath type accepts.
fn py_types(t: &str) -> &'static [&'static str] {
    match t {
        "boolean" => &["bool"],
        "array" => &["list", "_Projection"],
        "object" => &["dict", "OrderedDict"],
        "null" => &["NoneType"],
        "string" => &["unicode", "str"],
        "number" => &["float", "int", "long"],
        "expref" => &["_Expression"],
        _ => &[],
    }
}

/// `TYPES_MAP`: a Python type name as a JMESPath type.
fn jmespath_type(py: &str) -> &'static str {
    match py {
        "bool" => "boolean",
        "list" | "_Projection" => "array",
        "dict" | "OrderedDict" => "object",
        "NoneType" => "null",
        "unicode" | "str" => "string",
        "float" | "int" | "long" => "number",
        "_Expression" => "expref",
        _ => "unknown",
    }
}

fn type_error(function: &str, current: &Value, actual: &str, expected: &[&str]) -> Error {
    Error::new(
        Kind::JMESPathTypeError,
        format!(
            "In function {function}(), invalid type for value: {}, expected one of: {}, received: \"{actual}\"",
            str_of(current),
            str_list_repr(expected)
        ),
    )
}

pub fn unknown(name: &str) -> Result<Value, Error> {
    Err(Error::new(
        Kind::UnknownFunctionError,
        format!("Unknown function: {name}()"),
    ))
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "argument" } else { "arguments" }
}

fn validate(args: &[Value], sig: &Sig, name: &str) -> Result<(), Error> {
    validate_signature(args, sig.params, sig.variadic, name)
}

/// `Functions._validate_arguments`: the arity, then the types of the arguments the signature
/// names (a variadic function's extra arguments are not checked).
pub fn validate_signature(
    args: &[Value],
    params: &[&[&str]],
    variadic: bool,
    name: &str,
) -> Result<(), Error> {
    let want = params.len();
    if variadic {
        if args.len() < want {
            return Err(Error::new(
                Kind::VariadictArityError,
                format!(
                    "Expected at least {want} {} for function {name}(), received {}",
                    plural(want),
                    args.len()
                ),
            ));
        }
    } else if args.len() != want {
        return Err(Error::new(
            Kind::ArityError,
            format!(
                "Expected {want} {} for function {name}(), received {}",
                plural(want),
                args.len()
            ),
        ));
    }
    for (types, arg) in params.iter().zip(args) {
        if !types.is_empty() {
            check_single(arg, types, name)?;
        }
    }
    Ok(())
}

fn check_single(current: &Value, types: &[&str], name: &str) -> Result<(), Error> {
    let mut allowed: Vec<&str> = Vec::new();
    let mut subtypes: Vec<&'static [&'static str]> = Vec::new();
    for t in types {
        match t.split_once('-') {
            Some((ty, sub)) => {
                subtypes.push(py_types(sub));
                allowed.extend(py_types(ty));
            }
            None => allowed.extend(py_types(t)),
        }
    }
    let actual = current.type_name();
    if !allowed.contains(&actual) {
        return Err(type_error(name, current, jmespath_type(actual), types));
    }
    if subtypes.is_empty() {
        return Ok(());
    }
    let Value::List(items) = current else {
        return Ok(());
    };
    let allowed_sub: &[&str] = if subtypes.len() == 1 {
        subtypes[0]
    } else {
        let Some(first) = items.first() else {
            return Ok(());
        };
        let first_name = first.type_name();
        match subtypes.iter().find(|s| s.contains(&first_name)) {
            Some(s) => s,
            None => return Err(type_error(name, first, first_name, types)),
        }
    };
    for element in items.iter() {
        let actual = element.type_name();
        if !allowed_sub.contains(&actual) {
            return Err(type_error(name, element, actual, types));
        }
    }
    Ok(())
}

/// The built-in `sum`, as CPython 3.12 adds: a C long while the items are small ints, then
/// a double with Neumaier compensation while they are floats, then `+` on objects.
pub fn py_sum(items: &[Value]) -> Result<Value, Error> {
    let mut it = items.iter();
    let mut i_result: i64 = 0;
    let mut result = loop {
        let Some(item) = it.next() else {
            return Ok(Value::int(i_result));
        };
        if let Value::Int(b) = item
            && let Some(sum) = b.to_i64().and_then(|b| i_result.checked_add(b))
        {
            i_result = sum;
            continue;
        }
        break py_add(&Value::int(i_result), item)?;
    };
    if let Value::Float(start) = result {
        let mut f = start;
        let mut c = 0.0_f64;
        result = loop {
            let Some(item) = it.next() else {
                if c != 0.0 && c.is_finite() {
                    f += c;
                }
                return Ok(Value::Float(f));
            };
            match item {
                Value::Float(x) => {
                    let t = f + x;
                    if f.abs() >= x.abs() {
                        c += (f - t) + x;
                    } else {
                        c += (x - t) + f;
                    }
                    f = t;
                }
                Value::Int(b) if b.to_i64().is_some() => {
                    f += b.to_i64().unwrap_or_default() as f64;
                }
                other => {
                    if c != 0.0 && c.is_finite() {
                        f += c;
                    }
                    break py_add(&Value::Float(f), other)?;
                }
            }
        };
    }
    for item in it {
        result = py_add(&result, item)?;
    }
    Ok(result)
}

/// `a / b` for a sum and a length: an `int` divides into a correctly rounded float.
fn true_div(a: &Value, b: usize) -> Result<Value, Error> {
    const EXACT: i64 = 1 << 53;
    Ok(Value::Float(match a {
        Value::Int(i) => match i.to_i64() {
            Some(n) if n.abs() <= EXACT => n as f64 / b as f64,
            _ => {
                // Scale so the quotient has more bits than a double keeps, then round once.
                let shift = 64;
                let q: BigInt = (i << shift) / BigInt::from(b);
                let f = q.to_f64().unwrap_or(f64::INFINITY) / 2f64.powi(shift);
                if f.is_infinite() {
                    return Err(Error::overflow(
                        "integer division result too large for a float",
                    ));
                }
                f
            }
        },
        Value::Float(f) => f / b as f64,
        _ => return Err(Error::type_error("unsupported operand type(s) for /")),
    }))
}

/// The numeric value of a Unicode decimal digit (`Nd`); every `Nd` run starts at a zero.
fn decimal_value(c: char) -> Option<u32> {
    if c.is_ascii_digit() {
        return c.to_digit(10);
    }
    if get_general_category(c) != GeneralCategory::DecimalNumber {
        return None;
    }
    let mut start = c as u32;
    while start > 0
        && char::from_u32(start - 1)
            .is_some_and(|p| get_general_category(p) == GeneralCategory::DecimalNumber)
    {
        start -= 1;
    }
    Some((c as u32 - start) % 10)
}

/// The text `int()` and `float()` parse: Unicode digits as ASCII, outer whitespace removed.
fn ascii_number_text(s: &str) -> Option<String> {
    let trimmed = s.trim_matches(py_isspace);
    let mut out = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.push(char::from_digit(decimal_value(c)?, 10)?);
        }
    }
    Some(out)
}

/// Digits with single underscores between them, without the underscores.
fn digit_part(s: &str) -> Option<String> {
    if s.is_empty() || s.starts_with('_') || s.ends_with('_') || s.contains("__") {
        return None;
    }
    if !s.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    Some(s.replace('_', ""))
}

/// `int(s)` for a string, base 10.
pub fn py_int(s: &str) -> Option<BigInt> {
    let text = ascii_number_text(s)?;
    let (sign, digits) = match text.strip_prefix(['+', '-']) {
        Some(rest) => (&text[..1], rest),
        None => ("", text.as_str()),
    };
    let digits = digit_part(digits)?;
    BigInt::from_str(&format!("{}{digits}", if sign == "-" { "-" } else { "" })).ok()
}

/// `float(s)` for a string.
pub fn py_float(s: &str) -> Option<f64> {
    let text = ascii_number_text(s)?;
    let (negative, body) = match text.strip_prefix(['+', '-']) {
        Some(rest) => (text.starts_with('-'), rest),
        None => (false, text.as_str()),
    };
    let lower = body.to_ascii_lowercase();
    let value = if lower == "inf" || lower == "infinity" {
        f64::INFINITY
    } else if lower == "nan" {
        f64::NAN
    } else {
        let (mantissa, exponent) = match body.find(['e', 'E']) {
            Some(i) => (&body[..i], Some(&body[i + 1..])),
            None => (body, None),
        };
        let (int_part, frac_part) = match mantissa.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (mantissa, None),
        };
        let int_digits = if int_part.is_empty() {
            String::new()
        } else {
            digit_part(int_part)?
        };
        let frac_digits = match frac_part {
            None => String::new(),
            Some("") => String::new(),
            Some(f) => digit_part(f)?,
        };
        if int_digits.is_empty() && frac_digits.is_empty() {
            return None;
        }
        let mut literal = format!("{int_digits}.{frac_digits}");
        if literal.starts_with('.') {
            literal.insert(0, '0');
        }
        if let Some(exp) = exponent {
            let (esign, edigits) = match exp.strip_prefix(['+', '-']) {
                Some(rest) => (&exp[..1], rest),
                None => ("", exp),
            };
            literal.push('e');
            literal.push_str(esign);
            literal.push_str(&digit_part(edigits)?);
        }
        f64::from_str(&literal).ok()?
    };
    Some(if negative { -value } else { value })
}

/// A key of a pair `dict.update` takes: strings as they are, other hashables as `json.dumps`
/// would write the key.
fn update_key(k: &Value) -> Result<String, Error> {
    Ok(match k {
        Value::Str(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => float_repr(*f),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Null => "null".into(),
        other => {
            return Err(Error::type_error(format!(
                "unhashable type: '{}'",
                other.type_name()
            )));
        }
    })
}

/// `needle in haystack` for strings, by code point.
fn str_find(haystack: &str, needle: &str) -> Option<usize> {
    let hay: Vec<u32> = super::surrogate::points(haystack).collect();
    let needle: Vec<u32> = super::surrogate::points(needle).collect();
    if needle.is_empty() {
        return Some(0);
    }
    hay.windows(needle.len())
        .position(|w| w == needle.as_slice())
}

/// The items of an iterable as `list(x)` gives them, or `None` when it is not iterable.
fn iterate(v: &Value) -> Option<Vec<Value>> {
    match v {
        Value::List(l) => Some(l.to_vec()),
        Value::Str(s) => Some(
            super::surrogate::points(s)
                .map(|cp| Value::Str(super::surrogate::encode(&[cp])))
                .collect(),
        ),
        Value::Dict(d) => Some(d.keys().map(|k| Value::Str(k.clone())).collect()),
        _ => None,
    }
}

/// `merged.update(arg)`.
fn dict_update(merged: &mut Dict, arg: &Value) -> Result<(), Error> {
    if let Value::Dict(d) = arg {
        for (k, v) in d.iter() {
            merged.insert(k.clone(), v.clone());
        }
        return Ok(());
    }
    let Some(elements) = iterate(arg) else {
        return Err(Error::type_error(format!(
            "'{}' object is not iterable",
            arg.type_name()
        )));
    };
    for (i, element) in elements.iter().enumerate() {
        let Some(pair) = iterate(element) else {
            return Err(Error::type_error(format!(
                "cannot convert dictionary update sequence element #{i} to a sequence"
            )));
        };
        if pair.len() != 2 {
            return Err(Error::value_error(format!(
                "dictionary update sequence element #{i} has length {}; 2 is required",
                pair.len()
            )));
        }
        merged.insert(update_key(&pair[0])?, pair[1].clone());
    }
    Ok(())
}

/// A stable merge sort that compares with `<` only, as `list.sort` does.
fn stable_sort<T: Clone>(
    items: &[T],
    lt: &mut dyn FnMut(&T, &T) -> Result<bool, Error>,
) -> Result<Vec<T>, Error> {
    if items.len() <= 1 {
        return Ok(items.to_vec());
    }
    let mid = items.len() / 2;
    let left = stable_sort(&items[..mid], lt)?;
    let right = stable_sort(&items[mid..], lt)?;
    let mut out = Vec::with_capacity(items.len());
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        if lt(&right[j], &left[i])? {
            out.push(right[j].clone());
            j += 1;
        } else {
            out.push(left[i].clone());
            i += 1;
        }
    }
    out.extend_from_slice(&left[i..]);
    out.extend_from_slice(&right[j..]);
    Ok(out)
}

/// `max(items)` / `min(items)`: the first item that no later one beats.
fn extreme(items: &[Value], keys: &[Value], op: Op) -> Result<Value, Error> {
    let mut best = 0;
    for i in 1..items.len() {
        if py_compare(&keys[i], &keys[best], op)? {
            best = i;
        }
    }
    Ok(items[best].clone())
}

fn expref_node(v: &Value) -> &super::parser::Node {
    match v {
        Value::Expref(node) => node,
        // INFALLIBLE: the signature check accepts only an `_Expression` here.
        _ => unreachable!("expref argument checked by the signature"),
    }
}

/// `_create_key_func(...)(x)`.
fn key_of(
    interp: &Interpreter<'_>,
    expref: &Value,
    x: &Value,
    allowed: &[&str],
    function: &str,
) -> Result<Value, Error> {
    let result = interp.visit(expref_node(expref), x)?;
    let jtype = jmespath_type(result.type_name());
    if !allowed.contains(&jtype) {
        return Err(type_error(function, &result, jtype, allowed));
    }
    Ok(result)
}

/// `Functions().call_function(name, args)`.
pub fn call(name: &str, args: &[Value], interp: &Interpreter<'_>) -> Result<Value, Error> {
    let Some(sig) = signature(name) else {
        return unknown(name);
    };
    validate(args, &sig, name)?;
    let arg = &args[0];
    match name {
        "abs" => Ok(match arg {
            Value::Int(i) => Value::Int(i.abs()),
            Value::Float(f) => Value::Float(f.abs()),
            other => other.clone(),
        }),
        "avg" => match arg {
            Value::List(items) if !items.is_empty() => true_div(&py_sum(items)?, items.len()),
            _ => Ok(Value::Null),
        },
        "not_null" => Ok(args
            .iter()
            .find(|a| !matches!(a, Value::Null))
            .cloned()
            .unwrap_or(Value::Null)),
        "to_array" => Ok(match arg {
            Value::List(_) => arg.clone(),
            other => Value::list(vec![other.clone()]),
        }),
        "to_string" => Ok(match arg {
            Value::Str(_) => arg.clone(),
            other => Value::Str(json::dumps_compact(other)),
        }),
        "to_number" => match arg {
            Value::List(_) | Value::Dict(_) | Value::Bool(_) | Value::Null => Ok(Value::Null),
            Value::Int(_) | Value::Float(_) => Ok(arg.clone()),
            Value::Str(s) => Ok(match py_int(s) {
                Some(i) => Value::Int(i),
                None => py_float(s).map_or(Value::Null, Value::Float),
            }),
            Value::Expref(_) => Err(Error::type_error(
                "int() argument must be a string, a bytes-like object or a real number, not '_Expression'",
            )),
            Value::Foreign(f) => f.to_number(),
        },
        "contains" => {
            let search = &args[1];
            match arg {
                Value::List(items) => Ok(Value::Bool(py_contains(items, search))),
                Value::Str(subject) => match search {
                    Value::Str(s) => Ok(Value::Bool(str_find(subject, s).is_some())),
                    other => Err(Error::type_error(format!(
                        "'in <string>' requires string as left operand, not {}",
                        other.type_name()
                    ))),
                },
                _ => Ok(Value::Bool(false)),
            }
        }
        "length" => Ok(Value::int(match arg {
            Value::Str(s) => super::surrogate::len(s),
            Value::List(l) => l.len(),
            Value::Dict(d) => d.len(),
            _ => 0,
        } as i64)),
        "ends_with" | "starts_with" => {
            let (Value::Str(subject), Value::Str(part)) = (arg, &args[1]) else {
                return Ok(Value::Bool(false));
            };
            let (subject, part): (Vec<u32>, Vec<u32>) = (
                super::surrogate::points(subject).collect(),
                super::surrogate::points(part).collect(),
            );
            Ok(Value::Bool(if name == "ends_with" {
                subject.ends_with(&part)
            } else {
                subject.starts_with(&part)
            }))
        }
        "reverse" => Ok(match arg {
            Value::Str(s) => {
                let mut points: Vec<u32> = super::surrogate::points(s).collect();
                points.reverse();
                Value::Str(super::surrogate::encode(&points))
            }
            Value::List(l) => Value::list(l.iter().rev().cloned().collect()),
            other => other.clone(),
        }),
        "ceil" | "floor" => match arg {
            Value::Int(_) => Ok(arg.clone()),
            Value::Float(f) => {
                if f.is_nan() {
                    return Err(Error::value_error("cannot convert float NaN to integer"));
                }
                if f.is_infinite() {
                    return Err(Error::overflow("cannot convert float infinity to integer"));
                }
                let r = if name == "ceil" { f.ceil() } else { f.floor() };
                Ok(Value::Int(BigInt::from_f64(r).unwrap_or_default()))
            }
            other => Ok(other.clone()),
        },
        "join" => {
            let (Value::Str(sep), Value::List(items)) = (arg, &args[1]) else {
                return Ok(Value::Null);
            };
            let parts: Vec<&str> = items
                .iter()
                .map(|i| match i {
                    Value::Str(s) => s.as_str(),
                    _ => "",
                })
                .collect();
            Ok(Value::Str(parts.join(sep)))
        }
        "map" => {
            let Value::List(items) = &args[1] else {
                return Ok(Value::Null);
            };
            let node = expref_node(arg);
            let mut out = Vec::with_capacity(items.len());
            for element in items.iter() {
                out.push(interp.visit(node, element)?);
            }
            Ok(Value::list(out))
        }
        "max" | "min" => match arg {
            Value::List(items) if !items.is_empty() => {
                let op = if name == "max" { Op::Gt } else { Op::Lt };
                extreme(items, items, op)
            }
            _ => Ok(Value::Null),
        },
        "merge" => {
            let mut merged = Dict::new();
            for a in args {
                dict_update(&mut merged, a)?;
            }
            Ok(Value::dict(merged))
        }
        "sort" => match arg {
            Value::List(items) => Ok(Value::list(stable_sort(items, &mut |a, b| {
                py_compare(a, b, Op::Lt)
            })?)),
            other => Ok(other.clone()),
        },
        "sum" => match arg {
            Value::List(items) => py_sum(items),
            _ => Ok(Value::int(0)),
        },
        "keys" => Ok(match arg {
            Value::Dict(d) => Value::list(d.keys().map(|k| Value::Str(k.clone())).collect()),
            _ => Value::list(vec![]),
        }),
        "values" => Ok(match arg {
            Value::Dict(d) => Value::list(d.values().cloned().collect()),
            _ => Value::list(vec![]),
        }),
        "type" => Ok(match arg {
            Value::Str(_) => Value::Str("string".into()),
            Value::Bool(_) => Value::Str("boolean".into()),
            Value::List(_) => Value::Str("array".into()),
            Value::Dict(_) => Value::Str("object".into()),
            Value::Int(_) | Value::Float(_) => Value::Str("number".into()),
            Value::Null => Value::Str("null".into()),
            Value::Expref(_) | Value::Foreign(_) => Value::Null,
        }),
        "sort_by" => {
            let Value::List(items) = arg else {
                return Ok(arg.clone());
            };
            if items.is_empty() {
                return Ok(arg.clone());
            }
            let expref = &args[1];
            let first = interp.visit(expref_node(expref), &items[0])?;
            let required = jmespath_type(first.type_name());
            if required != "number" && required != "string" {
                return Err(type_error(
                    "sort_by",
                    &items[0],
                    required,
                    &["string", "number"],
                ));
            }
            let mut keyed = Vec::with_capacity(items.len());
            for item in items.iter() {
                let key = key_of(interp, expref, item, &[required], "sort_by")?;
                keyed.push((key, item.clone()));
            }
            let sorted = stable_sort(&keyed, &mut |a, b| py_compare(&a.0, &b.0, Op::Lt))?;
            Ok(Value::list(sorted.into_iter().map(|(_, v)| v).collect()))
        }
        "min_by" | "max_by" => {
            let Value::List(items) = arg else {
                return Ok(Value::Null);
            };
            if items.is_empty() {
                return Ok(Value::Null);
            }
            let expref = &args[1];
            let op = if name == "max_by" { Op::Gt } else { Op::Lt };
            let mut best = 0;
            let mut best_key = key_of(interp, expref, &items[0], &["number", "string"], name)?;
            for (i, item) in items.iter().enumerate().skip(1) {
                let key = key_of(interp, expref, item, &["number", "string"], name)?;
                if py_compare(&key, &best_key, op)? {
                    best = i;
                    best_key = key;
                }
            }
            Ok(items[best].clone())
        }
        _ => unknown(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floats(xs: &[f64]) -> Vec<Value> {
        xs.iter().map(|x| Value::Float(*x)).collect()
    }

    fn repr(v: Value) -> String {
        super::super::fmt::repr(&v, false)
    }

    #[test]
    fn sum_matches_cpython_312() {
        assert_eq!(repr(py_sum(&floats(&[0.1; 10])).unwrap()), "1.0");
        assert_eq!(
            repr(py_sum(&floats(&[0.1, 1e100, 0.1, -1e100])).unwrap()),
            "0.2"
        );
        assert_eq!(
            repr(py_sum(&floats(&[1e308, 1e308, -1e308])).unwrap()),
            "inf"
        );
        let mixed = vec![
            Value::int(1),
            Value::Float(0.1),
            Value::Float(0.2),
            Value::Int(BigInt::from(1u128 << 70)),
            Value::Float(0.3),
        ];
        assert_eq!(repr(py_sum(&mixed).unwrap()), "1.1805916207174113e+21");
    }

    #[test]
    fn numbers_parse_as_int_and_float_do() {
        assert_eq!(py_int(" 1_000 "), Some(BigInt::from(1000)));
        assert_eq!(py_int("1__0"), None);
        assert_eq!(py_int("١٢"), Some(BigInt::from(12)));
        assert_eq!(py_float("1e3"), Some(1000.0));
        assert_eq!(py_float(".5"), Some(0.5));
        assert_eq!(py_float("5."), Some(5.0));
        assert!(py_float("-Infinity").is_some_and(|f| f == f64::NEG_INFINITY));
        assert_eq!(py_float("1_0.5"), Some(10.5));
        assert_eq!(py_float("e3"), None);
    }
}
