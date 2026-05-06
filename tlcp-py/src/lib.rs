use pyo3::prelude::*;

/// Smoke-test entry point: returns whether the TLCP parser accepts `input`.
/// Replace with real bindings as the Python surface grows.
#[pyfunction]
fn _smoke_parse_ok(input: &str) -> bool {
    tlcp_core::Parser::new().parse(input).is_ok()
}

#[pymodule]
fn tlcp(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(_smoke_parse_ok, m)?)?;
    Ok(())
}
