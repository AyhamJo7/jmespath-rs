//! `jmespath/visitor.py`: `TreeInterpreter`, the evaluation of a parsed expression.

use std::rc::Rc;

use num_bigint::BigInt;
use num_traits::{One, ToPrimitive, Zero};

use super::errors::Error;
use super::functions;
use super::parser::{Kind, Node};
use super::value::{Dict, Op, Value, py_compare, py_eq, py_truthy};

/// Custom functions a caller adds (`Options(custom_functions=...)`), looked up before the
/// built-ins.
pub trait CustomFunctions {
    /// `Some(result)` when this registry has `name`; `None` to fall back to the built-ins.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        interp: &Interpreter<'_>,
    ) -> Option<Result<Value, Error>>;
}

pub struct Interpreter<'a> {
    pub custom: Option<&'a dyn CustomFunctions>,
}

/// `x in (0, 1)` for an `int` or `float`.
fn is_zero_or_one(v: &Value) -> bool {
    match v {
        Value::Int(i) => i.is_zero() || i.is_one(),
        Value::Float(f) => *f == 0.0 || *f == 1.0,
        _ => false,
    }
}

/// `_equals`: `0`/`1` never equal a boolean at the top level; otherwise Python `==`.
pub fn equals(x: &Value, y: &Value) -> bool {
    let special = if x.is_number() && is_zero_or_one(x) {
        matches!(y, Value::Bool(_))
    } else if y.is_number() && is_zero_or_one(y) {
        matches!(x, Value::Bool(_))
    } else {
        false
    };
    !special && py_eq(x, y)
}

fn is_comparable(v: &Value) -> bool {
    v.is_number() || matches!(v, Value::Str(_))
}

/// `_is_false`: `''`, `[]`, `{}`, `None` and `False` are false; `0` is not.
pub fn is_false(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => true,
        Value::Str(s) => s.is_empty(),
        Value::List(l) => l.is_empty(),
        Value::Dict(d) => d.is_empty(),
        _ => false,
    }
}

/// Python's index of a list with an `int`: negative from the end; out of range is `None`.
fn index_list(list: &[Value], i: &BigInt) -> Value {
    let Some(i) = i.to_i64() else {
        return Value::Null;
    };
    let len = list.len() as i64;
    let i = if i < 0 { i + len } else { i };
    if (0..len).contains(&i) {
        list[i as usize].clone()
    } else {
        Value::Null
    }
}

/// `list[slice(start, stop, step)]`.
pub fn slice_list(list: &[Value], parts: &[Option<BigInt>; 3]) -> Result<Vec<Value>, Error> {
    let clamp = |v: &BigInt| -> i128 {
        v.to_i128()
            .unwrap_or(if v.sign() == num_bigint::Sign::Minus {
                i128::MIN / 2
            } else {
                i128::MAX / 2
            })
    };
    let step = parts[2].as_ref().map_or(1, clamp);
    if step == 0 {
        return Err(Error::value_error("slice step cannot be zero"));
    }
    let len = list.len() as i128;
    let adjust = |v: Option<&BigInt>, default: i128, lower: i128, upper: i128| -> i128 {
        match v {
            None => default,
            Some(v) => {
                let mut v = clamp(v);
                if v < 0 {
                    v += len;
                    if v < lower {
                        v = lower;
                    }
                } else if v > upper {
                    v = upper;
                }
                v
            }
        }
    };
    let mut out = Vec::new();
    if step > 0 {
        let start = adjust(parts[0].as_ref(), 0, 0, len);
        let stop = adjust(parts[1].as_ref(), len, 0, len);
        let mut i = start;
        while i < stop {
            out.push(list[i as usize].clone());
            i += step;
        }
    } else {
        let start = adjust(parts[0].as_ref(), len - 1, -1, len - 1);
        let stop = adjust(parts[1].as_ref(), -1, -1, len - 1);
        let mut i = start;
        while i > stop {
            out.push(list[i as usize].clone());
            i += step;
        }
    }
    Ok(out)
}

impl Interpreter<'_> {
    pub fn visit(&self, node: &Node, value: &Value) -> Result<Value, Error> {
        match node.kind {
            Kind::Subexpression | Kind::IndexExpression | Kind::Pipe => {
                let mut result = value.clone();
                for child in &node.children {
                    result = self.visit(child, &result)?;
                }
                Ok(result)
            }
            Kind::Field => Ok(match (value, &node.value) {
                (Value::Dict(map), Value::Str(key)) => map.get(key).cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            }),
            Kind::Comparator => {
                let left = self.visit(&node.children[0], value)?;
                let right = self.visit(&node.children[1], value)?;
                let op = match &node.value {
                    Value::Str(s) => s.as_str(),
                    _ => "",
                };
                match op {
                    "eq" => Ok(Value::Bool(equals(&left, &right))),
                    "ne" => Ok(Value::Bool(!equals(&left, &right))),
                    _ => {
                        if !(is_comparable(&left) && is_comparable(&right)) {
                            return Ok(Value::Null);
                        }
                        let op = match op {
                            "lt" => Op::Lt,
                            "gt" => Op::Gt,
                            "lte" => Op::Le,
                            _ => Op::Ge,
                        };
                        Ok(Value::Bool(py_compare(&left, &right, op)?))
                    }
                }
            }
            Kind::Current | Kind::Identity => Ok(value.clone()),
            Kind::Expref => Ok(Value::Expref(Rc::new(node.children[0].clone()))),
            Kind::FunctionExpression => {
                let mut args = Vec::with_capacity(node.children.len());
                for child in &node.children {
                    args.push(self.visit(child, value)?);
                }
                let name = match &node.value {
                    Value::Str(s) => s.as_str(),
                    _ => "",
                };
                if let Some(result) = self.custom.and_then(|c| c.call(name, &args, self)) {
                    return result;
                }
                functions::call(name, &args, self)
            }
            Kind::FilterProjection => {
                let base = self.visit(&node.children[0], value)?;
                let Value::List(base) = base else {
                    return Ok(Value::Null);
                };
                let mut collected = Vec::new();
                for element in base.iter() {
                    if !is_false(&self.visit(&node.children[2], element)?) {
                        let current = self.visit(&node.children[1], element)?;
                        if !matches!(current, Value::Null) {
                            collected.push(current);
                        }
                    }
                }
                Ok(Value::list(collected))
            }
            Kind::Flatten => {
                let base = self.visit(&node.children[0], value)?;
                let Value::List(base) = base else {
                    return Ok(Value::Null);
                };
                let mut merged = Vec::new();
                for element in base.iter() {
                    match element {
                        Value::List(inner) => merged.extend(inner.iter().cloned()),
                        other => merged.push(other.clone()),
                    }
                }
                Ok(Value::list(merged))
            }
            Kind::Index => Ok(match (value, &node.value) {
                (Value::List(list), Value::Int(i)) => index_list(list, i),
                _ => Value::Null,
            }),
            Kind::Slice => match value {
                Value::List(list) => Ok(Value::list(slice_list(list, &node.slice)?)),
                _ => Ok(Value::Null),
            },
            Kind::KeyValPair => self.visit(&node.children[0], value),
            Kind::Literal => Ok(node.value.clone()),
            Kind::MultiSelectDict => {
                if matches!(value, Value::Null) {
                    return Ok(Value::Null);
                }
                let mut collected = Dict::new();
                for child in &node.children {
                    let key = match &child.value {
                        Value::Str(s) => s.clone(),
                        other => super::fmt::str_of(other),
                    };
                    let v = self.visit(child, value)?;
                    collected.insert(key, v);
                }
                Ok(Value::dict(collected))
            }
            Kind::MultiSelectList => {
                if matches!(value, Value::Null) {
                    return Ok(Value::Null);
                }
                let mut collected = Vec::with_capacity(node.children.len());
                for child in &node.children {
                    collected.push(self.visit(child, value)?);
                }
                Ok(Value::list(collected))
            }
            Kind::OrExpression => {
                let matched = self.visit(&node.children[0], value)?;
                if is_false(&matched) {
                    return self.visit(&node.children[1], value);
                }
                Ok(matched)
            }
            Kind::AndExpression => {
                let matched = self.visit(&node.children[0], value)?;
                if is_false(&matched) {
                    return Ok(matched);
                }
                self.visit(&node.children[1], value)
            }
            Kind::NotExpression => {
                let original = self.visit(&node.children[0], value)?;
                if original.is_number() && py_eq(&original, &Value::Int(BigInt::zero())) {
                    return Ok(Value::Bool(false));
                }
                Ok(Value::Bool(!py_truthy(&original)))
            }
            Kind::Projection => {
                let base = self.visit(&node.children[0], value)?;
                let Value::List(base) = base else {
                    return Ok(Value::Null);
                };
                self.project(&base, &node.children[1])
            }
            Kind::ValueProjection => {
                let base = self.visit(&node.children[0], value)?;
                let Value::Dict(map) = base else {
                    return Ok(Value::Null);
                };
                let values: Vec<Value> = map.values().cloned().collect();
                self.project(&values, &node.children[1])
            }
        }
    }

    fn project(&self, base: &[Value], rhs: &Node) -> Result<Value, Error> {
        let mut collected = Vec::new();
        for element in base {
            let current = self.visit(rhs, element)?;
            if !matches!(current, Value::Null) {
                collected.push(current);
            }
        }
        Ok(Value::list(collected))
    }
}
