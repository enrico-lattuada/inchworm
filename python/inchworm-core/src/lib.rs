//! The private compiled core of the inchworm Python packages: one extension module, so each
//! class has one Python type and every Rust static exists once.

use pyo3::prelude::*;

mod dimensions;
mod quantities;
mod units;

/// The compiled core module.
#[pymodule]
fn inchworm_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    add_submodule(m, "dimensions", dimensions::register)?;
    add_submodule(m, "units", units::register)?;
    add_submodule(m, "quantities", quantities::register)?;
    Ok(())
}

/// Adds the submodule `name`, filled by `register`, and makes it importable as
/// `inchworm_core.<name>`: Python finds extension submodules only through `sys.modules`.
fn add_submodule(
    parent: &Bound<'_, PyModule>,
    name: &str,
    register: fn(&Bound<'_, PyModule>) -> PyResult<()>,
) -> PyResult<()> {
    let py = parent.py();
    let module = PyModule::new(py, name)?;
    register(&module)?;
    parent.add_submodule(&module)?;
    // "inchworm_core.<name>"
    let qualified = format!("{}.{name}", env!("CARGO_CRATE_NAME"));
    py.import("sys")?
        .getattr("modules")?
        .set_item(qualified, &module)
}
