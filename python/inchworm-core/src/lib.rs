//! The private compiled core of the inchworm Python packages: one extension module, so each
//! class has one Python type and every Rust static exists once.

use std::{io, path::PathBuf};

use pyo3::{exceptions::PyOSError, prelude::*};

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

/// The Python `OSError` for failing to read the file at `path`, as `open` would raise it: with an
/// OS error number, Python picks the subclass (`FileNotFoundError`, `PermissionError`, ...) and
/// sets `errno`, `strerror`, and `filename`.
pub(crate) fn io_error_to_py(path: PathBuf, source: io::Error) -> PyErr {
    match source.raw_os_error() {
        Some(errno) => Python::attach(|py| {
            let strerror = py
                .import("os")
                .and_then(|os| os.call_method1("strerror", (errno,)))
                .and_then(|result| result.extract::<String>())
                .unwrap_or_else(|_| source.to_string());
            PyOSError::new_err((errno, strerror, path.into_os_string()))
        }),
        None => PyErr::from(source),
    }
}
