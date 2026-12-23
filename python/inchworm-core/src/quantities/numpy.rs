//! NumPy's protocols on quantities: ufuncs (`__array_ufunc__`) and other functions
//! (`__array_function__`).

pub(super) mod function;
pub(super) mod ufunc;

use inchworm_units::Unit;
use pyo3::prelude::*;

use super::{PyQuantity, Value, array_of_quantities, holds_quantities};

/// Whether `input` is a plain number (any `numbers.Number`, such as a `Fraction`) or a NumPy
/// value, which counts as dimensionless; another type may have units of its own, so it is left to
/// its own NumPy methods. An array of quantities is a `TypeError`: it is not an array of numbers.
fn is_plain(input: &Bound<'_, PyAny>, numpy: &Bound<'_, PyModule>) -> PyResult<bool> {
    if holds_quantities(input)? {
        return Err(array_of_quantities());
    }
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
