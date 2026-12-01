//! Values as the Python package holds them: `None`, `bool`, `int` (unbounded), `float`, `str`,
//! `list`, `dict` (insertion ordered), the `_Expression` object an `&expr` evaluates to, and any
//! other Python object a caller passes in (`Foreign`).

use std::cmp::Ordering;
use std::rc::Rc;

use indexmap::IndexMap;
use num_bigint::BigInt;
use num_traits::{FromPrimitive, ToPrimitive, Zero};

use super::errors::Error;
use super::parser::Node;

pub type Dict = IndexMap<String, Value>;

/// A Python object with no JSON form that a caller passes to `search` (a `datetime`, a
/// `Decimal`, a class of their own). Python's jmespath asks such an object only these things;
/// the defaults are what a plain Python object answers.
pub trait Foreign: std::fmt::Debug {
    /// `type(x).__name__`: what function type checks and their errors name.
    fn type_name(&self) -> &str;
    /// `str(x)`: what `to_string` writes (`json.dumps(..., default=str)`).
    fn str(&self) -> String;
    /// `repr(x)`.
    fn repr(&self) -> String {
        format!("<{} object>", self.type_name())
    }
    /// `isinstance(x, numbers.Number)`: comparators order it against numbers.
    fn is_number(&self) -> bool {
        false
    }
    /// `x == other` (a plain object is equal only to itself, which `py_eq` checks first).
    fn eq(&self, _other: &Value) -> bool {
        false
    }
    /// The order of `x` and `other` for `<`, `<=`, `>`, `>=`; `None` raises Python's
    /// `TypeError`.
    fn partial_cmp(&self, _other: &Value) -> Option<Ordering> {
        None
    }
    /// `bool(x)`.
    fn truthy(&self) -> bool {
        true
    }
    /// `to_number(x)`: `int(x)`, falling back to `float(x)` on `ValueError`.
    fn to_number(&self) -> Result<Value, Error> {
        Err(Error::type_error(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            self.type_name()
        )))
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(BigInt),
    Float(f64),
    Str(String),
    List(Rc<Vec<Value>>),
    Dict(Rc<Dict>),
    /// `visitor._Expression`: the node an `&expr` names.
    Expref(Rc<Node>),
    /// Any other Python object.
    Foreign(Rc<dyn Foreign>),
}

impl Value {
    pub fn list(items: Vec<Value>) -> Self {
        Self::List(Rc::new(items))
    }

    pub fn dict(map: Dict) -> Self {
        Self::Dict(Rc::new(map))
    }

    pub fn int(i: i64) -> Self {
        Self::Int(BigInt::from(i))
    }

    /// `type(value).__name__`.
    pub fn type_name(&self) -> &str {
        match self {
            Self::Null => "NoneType",
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Float(_) => "float",
            Self::Str(_) => "str",
            Self::List(_) => "list",
            Self::Dict(_) => "dict",
            Self::Expref(_) => "_Expression",
            Self::Foreign(f) => f.type_name(),
        }
    }

    /// An `int` or a `float`, not a `bool` (`_is_actual_number`).
    pub fn is_number(&self) -> bool {
        match self {
            Self::Int(_) | Self::Float(_) => true,
            Self::Foreign(f) => f.is_number(),
            _ => false,
        }
    }
}

/// A number as Python compares it: `bool` is `int` 0 or 1.
enum Num<'a> {
    Int(std::borrow::Cow<'a, BigInt>),
    Float(f64),
}

fn as_num(v: &Value) -> Option<Num<'_>> {
    match v {
        Value::Bool(b) => Some(Num::Int(std::borrow::Cow::Owned(BigInt::from(u8::from(
            *b,
        ))))),
        Value::Int(i) => Some(Num::Int(std::borrow::Cow::Borrowed(i))),
        Value::Float(f) => Some(Num::Float(*f)),
        _ => None,
    }
}

/// `int` against `float`, exactly, as CPython compares them. `None` when the float is NaN.
pub fn cmp_int_float(i: &BigInt, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f.is_infinite() {
        return Some(if f > 0.0 {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    let floor = f.floor();
    // INFALLIBLE: a finite float's floor is an integral value BigInt can hold.
    let fi = BigInt::from_f64(floor).unwrap_or_default();
    Some(match i.cmp(&fi) {
        Ordering::Less => Ordering::Less,
        Ordering::Greater => Ordering::Greater,
        Ordering::Equal if f == floor => Ordering::Equal,
        Ordering::Equal => Ordering::Less,
    })
}

fn cmp_nums(a: &Num, b: &Num) -> Option<Ordering> {
    match (a, b) {
        (Num::Int(x), Num::Int(y)) => Some(x.as_ref().cmp(y.as_ref())),
        (Num::Int(x), Num::Float(y)) => cmp_int_float(x, *y),
        (Num::Float(x), Num::Int(y)) => cmp_int_float(y, *x).map(Ordering::reverse),
        (Num::Float(x), Num::Float(y)) => x.partial_cmp(y),
    }
}

/// Python `a == b`.
pub fn py_eq(a: &Value, b: &Value) -> bool {
    if let (Some(x), Some(y)) = (as_num(a), as_num(b)) {
        return cmp_nums(&x, &y) == Some(Ordering::Equal);
    }
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::List(x), Value::List(y)) => {
            Rc::ptr_eq(x, y)
                || (x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| py_eq(p, q)))
        }
        (Value::Dict(x), Value::Dict(y)) => {
            Rc::ptr_eq(x, y)
                || (x.len() == y.len()
                    && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| py_eq(v, w))))
        }
        (Value::Expref(x), Value::Expref(y)) => Rc::ptr_eq(x, y),
        (Value::Foreign(x), Value::Foreign(y)) if Rc::ptr_eq(x, y) => true,
        (Value::Foreign(x), other) | (other, Value::Foreign(x)) => x.eq(other),
        _ => false,
    }
}

/// `x in list`: identity first, then `==`, as `PyObject_RichCompareBool` does.
pub fn py_contains(list: &[Value], item: &Value) -> bool {
    list.iter().any(|v| py_eq(v, item))
}

/// The operator symbol of a rich comparison, for its `TypeError`.
#[derive(Clone, Copy)]
pub enum Op {
    Lt,
    Le,
    Gt,
    Ge,
}

impl Op {
    fn symbol(self) -> &'static str {
        match self {
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }
}

/// Python `a <op> b` for numbers and strings; a `TypeError` for anything else.
pub fn py_compare(a: &Value, b: &Value, op: Op) -> Result<bool, Error> {
    let ord = if let (Some(x), Some(y)) = (as_num(a), as_num(b)) {
        cmp_nums(&x, &y)
    } else if let (Value::Str(x), Value::Str(y)) = (a, b) {
        Some(super::surrogate::cmp(x, y))
    } else if let (Value::List(x), Value::List(y)) = (a, b) {
        return list_compare(x, y, op);
    } else if let Some(o) = match (a, b) {
        (Value::Foreign(x), other) => x.partial_cmp(other),
        (other, Value::Foreign(y)) => y.partial_cmp(other).map(Ordering::reverse),
        _ => None,
    } {
        Some(o)
    } else {
        return Err(Error::type_error(format!(
            "'{}' not supported between instances of '{}' and '{}'",
            op.symbol(),
            a.type_name(),
            b.type_name()
        )));
    };
    Ok(match ord {
        None => false,
        Some(o) => match op {
            Op::Lt => o == Ordering::Less,
            Op::Le => o != Ordering::Greater,
            Op::Gt => o == Ordering::Greater,
            Op::Ge => o != Ordering::Less,
        },
    })
}

/// Lists compare item by item at the first unequal pair, then by length.
fn list_compare(x: &[Value], y: &[Value], op: Op) -> Result<bool, Error> {
    for (p, q) in x.iter().zip(y.iter()) {
        if !py_eq(p, q) {
            return py_compare(p, q, op);
        }
    }
    let (n, m) = (x.len(), y.len());
    Ok(match op {
        Op::Lt => n < m,
        Op::Le => n <= m,
        Op::Gt => n > m,
        Op::Ge => n >= m,
    })
}

/// `float(int)`: an `OverflowError` beyond the float range.
pub fn int_to_float(i: &BigInt) -> Result<f64, Error> {
    match i.to_f64() {
        Some(f) if f.is_finite() => Ok(f),
        _ => Err(Error::overflow("int too large to convert to float")),
    }
}

/// `a + b` for numbers (`sum` adds this way from `0`).
pub fn py_add(a: &Value, b: &Value) -> Result<Value, Error> {
    Ok(match (a, b) {
        (Value::Int(x), Value::Int(y)) => Value::Int(x + y),
        (Value::Int(x), Value::Float(y)) => Value::Float(int_to_float(x)? + y),
        (Value::Float(x), Value::Int(y)) => Value::Float(x + int_to_float(y)?),
        (Value::Float(x), Value::Float(y)) => Value::Float(x + y),
        _ => {
            return Err(Error::type_error(format!(
                "unsupported operand type(s) for +: '{}' and '{}'",
                a.type_name(),
                b.type_name()
            )));
        }
    })
}

/// Python truthiness (`not value`), for `!expr`.
pub fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => !i.is_zero(),
        Value::Float(f) => *f != 0.0,
        Value::Str(s) => !s.is_empty(),
        Value::List(l) => !l.is_empty(),
        Value::Dict(d) => !d.is_empty(),
        Value::Expref(_) => true,
        Value::Foreign(f) => f.truthy(),
    }
}
