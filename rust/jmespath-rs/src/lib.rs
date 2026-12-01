//! Python bindings for `jmespath/`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

#![allow(clippy::too_many_arguments)]
// Without the module (a front door links the crate as a plain library) nothing calls these.
#![cfg_attr(not(feature = "python-module"), allow(dead_code, unused_imports))]

use pyo3::prelude::*;

pub mod js;
pub mod port;
pub mod pyconv;
pub mod pynum;

#[allow(unused_imports)]
use pynum::Num;

fn error(message: String) -> PyErr {
    use pyo3::exceptions as e;
    const ORIGINAL_PACKAGES: &[&str] = &["jmespath"];
    /// The class made without running its `__init__`, for a constructor that takes other arguments
    /// than the message (or none): `__new__` keeps the message as the exception's `args`. A class
    /// whose own `__str__` reads what its `__init__` would have set is raised through a subclass of
    /// the same name and module that prints the message, so `except` on the class still catches it.
    fn without_init<'py>(
        py: Python<'py>,
        class: &Bound<'py, pyo3::types::PyType>,
        text: &str,
    ) -> Option<Bound<'py, PyAny>> {
        let builtins = py.import("builtins").ok()?;
        let base_str = builtins
            .getattr("BaseException")
            .ok()?
            .getattr("__str__")
            .ok()?;
        let target = if class.getattr("__str__").ok()?.is(&base_str) {
            class.clone()
        } else {
            let attrs = pyo3::types::PyDict::new(py);
            attrs.set_item("__str__", &base_str).ok()?;
            for key in ["__module__", "__qualname__", "__doc__"] {
                attrs.set_item(key, class.getattr(key).ok()?).ok()?;
            }
            builtins
                .getattr("type")
                .ok()?
                .call1((class.name().ok()?, (class,), attrs))
                .ok()?
                .cast_into::<pyo3::types::PyType>()
                .ok()?
        };
        let value = target.call_method1("__new__", (&target, text)).ok()?;
        value.is_instance(class).ok()?.then_some(value)
    }
    /// `Err("Kind: text")` for a `Kind` the match below does not know: a built-in exception's name or
    /// `package.module.Class`, called with the text, or made without its `__init__` when that takes
    /// other arguments. None when it names no `Exception` subclass or no instance can be made.
    fn named_error(kind: &str, text: &str) -> Option<PyErr> {
        Python::attach(|py| {
            // Each dotted part must be a Python identifier, by Python's own rules (`str.isidentifier`).
            let identifier = |part: &str| {
                pyo3::types::PyString::new(py, part)
                    .call_method0("isidentifier")
                    .and_then(|ok| ok.extract::<bool>())
                    .unwrap_or(false)
            };
            if !kind.split('.').all(identifier) {
                return None;
            }
            let (module, name) = kind.rsplit_once('.').unwrap_or(("builtins", kind));
            let target_mod = if module == "builtins" {
                py.import("builtins").ok()?.into_any()
            } else {
                let sys_modules = py.import("sys").ok()?.getattr("modules").ok()?;
                let top = module.split('.').next().unwrap_or(module);
                match sys_modules.get_item(module) {
                    Ok(loaded) => loaded,
                    Err(_) if ORIGINAL_PACKAGES.contains(&top) => {
                        py.import(module).ok()?.into_any()
                    }
                    Err(_) => return None,
                }
            };
            let class = target_mod.getattr(name).ok()?;
            let class = class.cast_into::<pyo3::types::PyType>().ok()?;
            if !class
                .is_subclass_of::<pyo3::exceptions::PyException>()
                .ok()?
            {
                return None;
            }
            let value = match class.call1((text,)) {
                Ok(value) if value.is_instance(&class).ok()? => value,
                _ => without_init(py, &class, text)?,
            };
            Some(PyErr::from_value(value))
        })
    }
    let (kind, text) = message.split_once(": ").unwrap_or(("", message.as_str()));
    let text = text.to_string();
    match kind {
        "TypeError" => e::PyTypeError::new_err(text),
        "KeyError" => e::PyKeyError::new_err(text),
        "IndexError" => e::PyIndexError::new_err(text),
        "OverflowError" => e::PyOverflowError::new_err(text),
        "ZeroDivisionError" => e::PyZeroDivisionError::new_err(text),
        "AttributeError" => e::PyAttributeError::new_err(text),
        "RuntimeError" => e::PyRuntimeError::new_err(text),
        "NotImplementedError" => e::PyNotImplementedError::new_err(text),
        "LookupError" => e::PyLookupError::new_err(text),
        "ArithmeticError" => e::PyArithmeticError::new_err(text),
        "UnicodeError" => e::PyUnicodeError::new_err(text),
        "ValueError" => e::PyValueError::new_err(text),
        _ => named_error(kind, &text).unwrap_or_else(|| e::PyValueError::new_err(message)),
    }
}

fn compile_inner(expression: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let expression: serde_json::Value = crate::pyconv::FromPy::from_py(&expression)?;
    let out = port::compile(expression)?;
    Ok(out)
}

/// `compile`.
#[pyfunction]
#[pyo3(name = "compile", signature = (expression))]
fn compile(py: Python<'_>, expression: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    compile_inner(expression)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn search_inner(
    expression: Bound<'_, PyAny>,
    data: Bound<'_, PyAny>,
    options: Option<Bound<'_, PyAny>>,
) -> Result<serde_json::Value, String> {
    let expression: serde_json::Value = crate::pyconv::FromPy::from_py(&expression)?;
    let data: serde_json::Value = crate::pyconv::FromPy::from_py(&data)?;
    let options: Option<serde_json::Value> = match &options {
        None => None,
        Some(v) => Some(crate::pyconv::FromPy::from_py(v)?),
    };
    let out = port::search(expression, data, options)?;
    Ok(out)
}

/// `search`.
#[pyfunction]
#[pyo3(name = "search", signature = (expression, data, options=None))]
fn search(
    py: Python<'_>,
    expression: Bound<'_, PyAny>,
    data: Bound<'_, PyAny>,
    options: Option<Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    search_inner(expression, data, options)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn comparator_inner(
    name: Bound<'_, PyAny>,
    first: Bound<'_, PyAny>,
    second: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let name: serde_json::Value = crate::pyconv::FromPy::from_py(&name)?;
    let first: serde_json::Value = crate::pyconv::FromPy::from_py(&first)?;
    let second: serde_json::Value = crate::pyconv::FromPy::from_py(&second)?;
    let out = port::comparator(name, first, second)?;
    Ok(out)
}

/// `comparator`.
#[pyfunction]
#[pyo3(name = "comparator", signature = (name, first, second))]
fn comparator(
    py: Python<'_>,
    name: Bound<'_, PyAny>,
    first: Bound<'_, PyAny>,
    second: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    comparator_inner(name, first, second)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn current_node_inner() -> Result<serde_json::Value, String> {
    let out = port::current_node()?;
    Ok(out)
}

/// `current_node`.
#[pyfunction]
#[pyo3(name = "current_node", signature = ())]
fn current_node(py: Python<'_>) -> PyResult<Py<PyAny>> {
    current_node_inner()
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn expref_inner(expression: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let expression: serde_json::Value = crate::pyconv::FromPy::from_py(&expression)?;
    let out = port::expref(expression)?;
    Ok(out)
}

/// `expref`.
#[pyfunction]
#[pyo3(name = "expref", signature = (expression))]
fn expref(py: Python<'_>, expression: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    expref_inner(expression)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn function_expression_inner(
    name: Bound<'_, PyAny>,
    args: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let name: serde_json::Value = crate::pyconv::FromPy::from_py(&name)?;
    let args: serde_json::Value = crate::pyconv::FromPy::from_py(&args)?;
    let out = port::function_expression(name, args)?;
    Ok(out)
}

/// `function_expression`.
#[pyfunction]
#[pyo3(name = "function_expression", signature = (name, args))]
fn function_expression(
    py: Python<'_>,
    name: Bound<'_, PyAny>,
    args: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    function_expression_inner(name, args)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn field_inner(name: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let name: serde_json::Value = crate::pyconv::FromPy::from_py(&name)?;
    let out = port::field(name)?;
    Ok(out)
}

/// `field`.
#[pyfunction]
#[pyo3(name = "field", signature = (name))]
fn field(py: Python<'_>, name: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    field_inner(name)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn filter_projection_inner(
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
    comparator: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let left: serde_json::Value = crate::pyconv::FromPy::from_py(&left)?;
    let right: serde_json::Value = crate::pyconv::FromPy::from_py(&right)?;
    let comparator: serde_json::Value = crate::pyconv::FromPy::from_py(&comparator)?;
    let out = port::filter_projection(left, right, comparator)?;
    Ok(out)
}

/// `filter_projection`.
#[pyfunction]
#[pyo3(name = "filter_projection", signature = (left, right, comparator))]
fn filter_projection(
    py: Python<'_>,
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
    comparator: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    filter_projection_inner(left, right, comparator)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn flatten_inner(node: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let node: serde_json::Value = crate::pyconv::FromPy::from_py(&node)?;
    let out = port::flatten(node)?;
    Ok(out)
}

/// `flatten`.
#[pyfunction]
#[pyo3(name = "flatten", signature = (node))]
fn flatten(py: Python<'_>, node: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    flatten_inner(node)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn identity_inner() -> Result<serde_json::Value, String> {
    let out = port::identity()?;
    Ok(out)
}

/// `identity`.
#[pyfunction]
#[pyo3(name = "identity", signature = ())]
fn identity(py: Python<'_>) -> PyResult<Py<PyAny>> {
    identity_inner()
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn index_inner(index: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let index: serde_json::Value = crate::pyconv::FromPy::from_py(&index)?;
    let out = port::index(index)?;
    Ok(out)
}

/// `index`.
#[pyfunction]
#[pyo3(name = "index", signature = (index))]
fn index(py: Python<'_>, index: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    index_inner(index)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn index_expression_inner(children: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let children: serde_json::Value = crate::pyconv::FromPy::from_py(&children)?;
    let out = port::index_expression(children)?;
    Ok(out)
}

/// `index_expression`.
#[pyfunction]
#[pyo3(name = "index_expression", signature = (children))]
fn index_expression(py: Python<'_>, children: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    index_expression_inner(children)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn key_val_pair_inner(
    key_name: Bound<'_, PyAny>,
    node: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let key_name: serde_json::Value = crate::pyconv::FromPy::from_py(&key_name)?;
    let node: serde_json::Value = crate::pyconv::FromPy::from_py(&node)?;
    let out = port::key_val_pair(key_name, node)?;
    Ok(out)
}

/// `key_val_pair`.
#[pyfunction]
#[pyo3(name = "key_val_pair", signature = (key_name, node))]
fn key_val_pair(
    py: Python<'_>,
    key_name: Bound<'_, PyAny>,
    node: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    key_val_pair_inner(key_name, node)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn literal_inner(literal_value: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let literal_value: serde_json::Value = crate::pyconv::FromPy::from_py(&literal_value)?;
    let out = port::literal(literal_value)?;
    Ok(out)
}

/// `literal`.
#[pyfunction]
#[pyo3(name = "literal", signature = (literal_value))]
fn literal(py: Python<'_>, literal_value: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    literal_inner(literal_value)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn multi_select_dict_inner(nodes: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let nodes: serde_json::Value = crate::pyconv::FromPy::from_py(&nodes)?;
    let out = port::multi_select_dict(nodes)?;
    Ok(out)
}

/// `multi_select_dict`.
#[pyfunction]
#[pyo3(name = "multi_select_dict", signature = (nodes))]
fn multi_select_dict(py: Python<'_>, nodes: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    multi_select_dict_inner(nodes)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn multi_select_list_inner(nodes: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let nodes: serde_json::Value = crate::pyconv::FromPy::from_py(&nodes)?;
    let out = port::multi_select_list(nodes)?;
    Ok(out)
}

/// `multi_select_list`.
#[pyfunction]
#[pyo3(name = "multi_select_list", signature = (nodes))]
fn multi_select_list(py: Python<'_>, nodes: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    multi_select_list_inner(nodes)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn or_expression_inner(
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let left: serde_json::Value = crate::pyconv::FromPy::from_py(&left)?;
    let right: serde_json::Value = crate::pyconv::FromPy::from_py(&right)?;
    let out = port::or_expression(left, right)?;
    Ok(out)
}

/// `or_expression`.
#[pyfunction]
#[pyo3(name = "or_expression", signature = (left, right))]
fn or_expression(
    py: Python<'_>,
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    or_expression_inner(left, right)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn and_expression_inner(
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let left: serde_json::Value = crate::pyconv::FromPy::from_py(&left)?;
    let right: serde_json::Value = crate::pyconv::FromPy::from_py(&right)?;
    let out = port::and_expression(left, right)?;
    Ok(out)
}

/// `and_expression`.
#[pyfunction]
#[pyo3(name = "and_expression", signature = (left, right))]
fn and_expression(
    py: Python<'_>,
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    and_expression_inner(left, right)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn not_expression_inner(expr: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let expr: serde_json::Value = crate::pyconv::FromPy::from_py(&expr)?;
    let out = port::not_expression(expr)?;
    Ok(out)
}

/// `not_expression`.
#[pyfunction]
#[pyo3(name = "not_expression", signature = (expr))]
fn not_expression(py: Python<'_>, expr: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    not_expression_inner(expr)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn pipe_inner(
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let left: serde_json::Value = crate::pyconv::FromPy::from_py(&left)?;
    let right: serde_json::Value = crate::pyconv::FromPy::from_py(&right)?;
    let out = port::pipe(left, right)?;
    Ok(out)
}

/// `pipe`.
#[pyfunction]
#[pyo3(name = "pipe", signature = (left, right))]
fn pipe(py: Python<'_>, left: Bound<'_, PyAny>, right: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    pipe_inner(left, right)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn projection_inner(
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let left: serde_json::Value = crate::pyconv::FromPy::from_py(&left)?;
    let right: serde_json::Value = crate::pyconv::FromPy::from_py(&right)?;
    let out = port::projection(left, right)?;
    Ok(out)
}

/// `projection`.
#[pyfunction]
#[pyo3(name = "projection", signature = (left, right))]
fn projection(
    py: Python<'_>,
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    projection_inner(left, right)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn subexpression_inner(children: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let children: serde_json::Value = crate::pyconv::FromPy::from_py(&children)?;
    let out = port::subexpression(children)?;
    Ok(out)
}

/// `subexpression`.
#[pyfunction]
#[pyo3(name = "subexpression", signature = (children))]
fn subexpression(py: Python<'_>, children: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    subexpression_inner(children)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn slice_inner(
    start: Bound<'_, PyAny>,
    end: Bound<'_, PyAny>,
    step: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let start: serde_json::Value = crate::pyconv::FromPy::from_py(&start)?;
    let end: serde_json::Value = crate::pyconv::FromPy::from_py(&end)?;
    let step: serde_json::Value = crate::pyconv::FromPy::from_py(&step)?;
    let out = port::slice(start, end, step)?;
    Ok(out)
}

/// `slice`.
#[pyfunction]
#[pyo3(name = "slice", signature = (start, end, step))]
fn slice(
    py: Python<'_>,
    start: Bound<'_, PyAny>,
    end: Bound<'_, PyAny>,
    step: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    slice_inner(start, end, step)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn value_projection_inner(
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let left: serde_json::Value = crate::pyconv::FromPy::from_py(&left)?;
    let right: serde_json::Value = crate::pyconv::FromPy::from_py(&right)?;
    let out = port::value_projection(left, right)?;
    Ok(out)
}

/// `value_projection`.
#[pyfunction]
#[pyo3(name = "value_projection", signature = (left, right))]
fn value_projection(
    py: Python<'_>,
    left: Bound<'_, PyAny>,
    right: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    value_projection_inner(left, right)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn with_str_method_inner(cls: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let cls: serde_json::Value = crate::pyconv::FromPy::from_py(&cls)?;
    let out = port::with_str_method(cls)?;
    Ok(out)
}

/// `with_str_method`.
#[pyfunction]
#[pyo3(name = "with_str_method", signature = (cls))]
fn with_str_method(py: Python<'_>, cls: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    with_str_method_inner(cls)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn with_repr_method_inner(cls: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let cls: serde_json::Value = crate::pyconv::FromPy::from_py(&cls)?;
    let out = port::with_repr_method(cls)?;
    Ok(out)
}

/// `with_repr_method`.
#[pyfunction]
#[pyo3(name = "with_repr_method", signature = (cls))]
fn with_repr_method(py: Python<'_>, cls: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    with_repr_method_inner(cls)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

#[cfg(feature = "python-module")]
#[pymodule]
#[pyo3(name = "_native")]
fn native_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(crate::compile, m)?)?;
    m.add_function(wrap_pyfunction!(crate::search, m)?)?;
    m.add_function(wrap_pyfunction!(crate::comparator, m)?)?;
    m.add_function(wrap_pyfunction!(crate::current_node, m)?)?;
    m.add_function(wrap_pyfunction!(crate::expref, m)?)?;
    m.add_function(wrap_pyfunction!(crate::function_expression, m)?)?;
    m.add_function(wrap_pyfunction!(crate::field, m)?)?;
    m.add_function(wrap_pyfunction!(crate::filter_projection, m)?)?;
    m.add_function(wrap_pyfunction!(crate::flatten, m)?)?;
    m.add_function(wrap_pyfunction!(crate::identity, m)?)?;
    m.add_function(wrap_pyfunction!(crate::index, m)?)?;
    m.add_function(wrap_pyfunction!(crate::index_expression, m)?)?;
    m.add_function(wrap_pyfunction!(crate::key_val_pair, m)?)?;
    m.add_function(wrap_pyfunction!(crate::literal, m)?)?;
    m.add_function(wrap_pyfunction!(crate::multi_select_dict, m)?)?;
    m.add_function(wrap_pyfunction!(crate::multi_select_list, m)?)?;
    m.add_function(wrap_pyfunction!(crate::or_expression, m)?)?;
    m.add_function(wrap_pyfunction!(crate::and_expression, m)?)?;
    m.add_function(wrap_pyfunction!(crate::not_expression, m)?)?;
    m.add_function(wrap_pyfunction!(crate::pipe, m)?)?;
    m.add_function(wrap_pyfunction!(crate::projection, m)?)?;
    m.add_function(wrap_pyfunction!(crate::subexpression, m)?)?;
    m.add_function(wrap_pyfunction!(crate::slice, m)?)?;
    m.add_function(wrap_pyfunction!(crate::value_projection, m)?)?;
    m.add_function(wrap_pyfunction!(crate::with_str_method, m)?)?;
    m.add_function(wrap_pyfunction!(crate::with_repr_method, m)?)?;
    Ok(())
}
