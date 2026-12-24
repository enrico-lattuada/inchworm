//! [`Exponent`]: what `**` and NumPy's `power` raise a magnitude and its unit to.

use super::convert::convert;

use inchworm_dimensions::{CompatPolicy, Exp};
use inchworm_units::{DeltaUnit, Unit};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyFloat, PyInt},
};

/// An exponent that Python gives, as a plain number or an array of them.
pub(super) struct Exponent<'py> {
    /// What to raise the magnitude to.
    pub(super) value: Bound<'py, PyAny>,
    /// What to raise the unit to, if `value` is exact; else the base has to be dimensionless.
    pub(super) exact: Option<Exp>,
}

impl<'py> Exponent<'py> {
    /// The exponent `value`, in `unit` if it is a quantity: `200 %` is 2.
    ///
    /// # Errors
    ///
    /// Returns `UnitError` if `unit` is not dimensionless under `policy`.
    pub(super) fn new(
        value: Bound<'py, PyAny>,
        unit: Option<&Unit>,
        policy: &CompatPolicy,
    ) -> PyResult<Self> {
        let one = Unit::Delta(DeltaUnit::dimensionless());
        let value = match unit {
            Some(unit) => {
                let converter = unit
                    .converter_to_with(&one, policy)
                    .map_err(crate::units::to_py)?;
                convert(value, converter)?
            }
            None => value,
        };
        let exact = exact(&value)?;
        Ok(Self {
            value: match exact {
                Some(exp) if as_float(&value).is_none() => number(value.py(), exp)?,
                _ => value,
            },
            exact,
        })
    }

    /// `base ** self`, on magnitudes. On floats as in Rust and NumPy: Python raises for
    /// `0.0 ** -1`, and gives a complex number for `(-8.0) ** 0.5`.
    pub(super) fn raise(&self, base: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        match (as_float(base), as_float(&self.value)) {
            (Some(base), Some(exponent)) => {
                Ok(PyFloat::new(self.value.py(), base.powf(exponent)).into_any())
            }
            _ => base.pow(&self.value, base.py().None()),
        }
    }
}

/// The error for an exponent that is not exact, on a base that `err` says is not dimensionless.
pub(super) fn not_exact(err: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(format!(
        "{err}; a quantity with a dimension takes an exact scalar exponent, an int or a Fraction \
        (or use np.sqrt, np.cbrt)"
    ))
}

/// `value` as a float, if it is an `int` or a `float`.
fn as_float(value: &Bound<'_, PyAny>) -> Option<f64> {
    (value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>())
        .then(|| value.extract().ok())
        .flatten()
}

/// `exp` as an `int` or a `float`. NumPy would take a `Fraction` for an object, and raise an array
/// to it one element at a time, into an array of objects.
fn number(py: Python<'_>, exp: Exp) -> PyResult<Bound<'_, PyAny>> {
    if exp.den() == 1 {
        return Ok(exp.num().into_pyobject(py)?.into_any());
    }
    Ok(PyFloat::new(py, exp.num() as f64 / exp.den() as f64).into_any())
}

/// The exact value of `value` as an exponent: an `int`, an integral `float`, or a rational such as
/// a `Fraction`; `None` for anything else, such as an array or `0.5`.
fn exact(value: &Bound<'_, PyAny>) -> PyResult<Option<Exp>> {
    if value.is_instance_of::<PyInt>() {
        Ok(value.extract::<i64>().ok().map(Exp::int))
    } else if value.is_instance_of::<PyFloat>() {
        let float: f64 = value.extract()?;
        // Within -2^53 and +2^53, a float without a fractional part is an exact integer; beyond,
        // the spacing between floats exceeds 1.
        Ok(
            (float.fract() == 0.0 && float.abs() < 9.007_199_254_740_992e15)
                .then(|| Exp::int(float as i64)),
        )
    } else if value.is_instance(&value.py().import("numbers")?.getattr("Rational")?)? {
        let (Ok(num), Ok(den)) = (
            value.getattr("numerator")?.extract::<i64>(),
            value.getattr("denominator")?.extract::<i64>(),
        ) else {
            return Ok(None);
        };
        Ok(Exp::new(num, den).ok())
    } else {
        Ok(None)
    }
}
