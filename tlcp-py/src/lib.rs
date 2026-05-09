use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;

use tlcp_core::{Annotation, ExprValue, Identifier, ParsedExpr, Value};

/// Smoke-test entry point: returns whether the TLCP parser accepts `input`.
/// Replace with real bindings as the Python surface grows.
#[pyfunction]
fn _smoke_parse_ok(input: &str) -> bool {
    tlcp_core::Parser::new().parse(input).is_ok()
}

#[pyclass(unsendable, name="Expr")]
#[derive(Debug, Clone)]
struct PyExpr(ParsedExpr);

#[pyclass(unsendable, name="Value")]
struct PyValue(FreeValue);

#[derive(Debug, Clone)]
enum FreeValue{
    Nat(u64),
    Option(Option<Box<FreeValue>>),
    Ref(Box<FreeValue>),
    Unit,
    Unary(FreeUnary),
    Exception,
}

#[derive(Debug, Clone)]
struct FreeUnary {
    var: Identifier,
    term: PyExpr,
    bindings: HashMap<Identifier, FreeValue>
}

impl<'expr, A> From<Value<'expr, A>> for FreeValue
where A: Annotation
{
    fn from(value: Value<'expr, A>) -> Self {
        match value {
            Value::Nat(n) => FreeValue::Nat(n),
            Value::Option(o) => {
                FreeValue::Option(o.map(|o| Box::new(FreeValue::from(*o))))
            },
            Value::Ref(r) => {
                FreeValue::Ref(Box::new(FreeValue::from(r.borrow().clone())))
            },
            Value::Unit => FreeValue::Unit,
            Value::Unary(u) => { unimplemented!() },
            Value::Exception => FreeValue::Exception,
        }
    }
}

#[pymethods]
impl PyExpr {
    fn evaluate(&self) -> PyResult<PyValue> {
        Ok(PyValue(self.0.evaluate().into()))
    }
}

#[pyfunction]
fn parse(input: &str) -> PyResult<PyExpr> {
    tlcp_core::Parser::new().parse(input)
        .map_err(|e| PyRuntimeError::new_err(e.to_string()).into())
        .map(|x| PyExpr(x))
}


#[pymodule]
fn tlcp(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(_smoke_parse_ok, m)?)?;
    m.add_function(wrap_pyfunction!(parse, m)?)?;
    Ok(())
}
