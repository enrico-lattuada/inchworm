//! The private compiled core of the inchworm Python packages: one extension module, so each
//! class has one Python type and every Rust static exists once.

use pyo3::prelude::*;

/// The compiled core module.
#[pymodule]
fn inchworm_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
