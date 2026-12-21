//! NumPy's protocols on quantities: ufuncs (`__array_ufunc__`).

pub(super) mod ufunc;

use inchworm_units::Unit;
use pyo3::{exceptions::PyValueError, prelude::*};

use super::{PyQuantity, Value};
use crate::units::get_default_registry;

/// Whether `input` is a plain number (any `numbers.Number`, such as a `Fraction`) or a NumPy
/// value, which counts as dimensionless; another type may have units of its own, so it is left to
/// its own NumPy methods.
fn is_plain(input: &Bound<'_, PyAny>, numpy: &Bound<'_, PyModule>) -> PyResult<bool> {
    Ok(
        input.is_instance(&input.py().import("numbers")?.getattr("Number")?)?
            || input.is_instance(&numpy.getattr("ndarray")?)?
            || input.is_instance(&numpy.getattr("generic")?)?,
    )
}

/// `result` as a quantity in `unit`, or as it is without one.
fn wrap(result: Bound<'_, PyAny>, unit: Option<&Unit>) -> PyResult<Py<PyAny>> {
    match unit {
        Some(unit) => Ok(Py::new(
            result.py(),
            PyQuantity::with(Value::new(&result)?, unit.clone()),
        )?
        .into_any()),
        None => Ok(result.unbind()),
    }
}

/// The radian of the default registry: the unit angles are converted to.
fn radian(py: Python<'_>) -> PyResult<Unit> {
    get_default_registry(py)?
        .borrow(py)
        .0
        .get("rad")
        .ok_or_else(|| PyValueError::new_err("the default registry has no unit `rad`"))
}
