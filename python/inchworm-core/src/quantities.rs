//! Bindings for `inchworm-quantities`: `Quantity`, `QuantityError`.

use std::cmp::Ordering;

use inchworm_quantities::{Quantity, QuantityError};
use inchworm_units::Unit;
use pyo3::prelude::*;

use crate::units::{PyUnit, PyUnitRegistry};

mod exceptions {
    use pyo3::{create_exception, exceptions::PyValueError};
    create_exception!(
        inchworm_quantities,
        QuantityError,
        PyValueError,
        "A quantity operation failed: two readings added, a reading scaled, ..."
    );
}
use exceptions::QuantityError as PyQuantityError;

/// The Python exception for `err`.
fn to_py(err: QuantityError) -> PyErr {
    match err {
        QuantityError::Unit(err) => crate::units::to_py(err),
        err => PyQuantityError::new_err(err.to_string()),
    }
}

/// A magnitude in a unit.
#[pyclass(name = "Quantity", module = "inchworm_quantities", frozen, eq)]
#[derive(Clone, PartialEq)]
pub struct PyQuantity(pub Quantity<f64>);

/// The right operand of `*` and `/`: a quantity, a unit, or a number.
#[derive(FromPyObject)]
enum Operand<'py> {
    Quantity(PyRef<'py, PyQuantity>),
    Unit(PyRef<'py, PyUnit>),
    Number(f64),
}

#[pymethods]
impl PyQuantity {
    #[new]
    fn new(magnitude: f64, unit: &PyUnit) -> Self {
        Self(Quantity::new(magnitude, unit.0.clone()))
    }

    /// The quantity a text describes: a magnitude, a space, then a unit (`"9.81 m/s^2"`).
    #[staticmethod]
    fn parse(registry: &PyUnitRegistry, text: &str) -> PyResult<Self> {
        Quantity::parse(&registry.0, text).map(Self).map_err(to_py)
    }

    /// The magnitude, in `unit`.
    #[getter]
    fn magnitude(&self) -> f64 {
        *self.0.magnitude()
    }

    /// The unit the magnitude is expressed in.
    #[getter]
    fn unit(&self) -> PyUnit {
        PyUnit(self.0.unit().clone())
    }

    /// This quantity in `unit`: `5 km` to `m` is `5000 m`.
    fn to(&self, unit: &PyUnit) -> PyResult<Self> {
        self.0.to(&unit.0).map(Self).map_err(to_py)
    }

    fn __add__(&self, rhs: &Self) -> PyResult<Self> {
        self.0.try_add(&rhs.0).map(Self).map_err(to_py)
    }

    fn __sub__(&self, rhs: &Self) -> PyResult<Self> {
        self.0.try_sub(&rhs.0).map(Self).map_err(to_py)
    }

    fn __mul__(&self, rhs: Operand<'_>) -> PyResult<Self> {
        match rhs {
            Operand::Quantity(q) => self.0.try_mul(&q.0).map(Self).map_err(to_py),
            Operand::Number(n) => self.0.try_mul_scalar(n).map(Self).map_err(to_py),
            Operand::Unit(unit) => self
                .0
                .try_mul(&Quantity::new(1.0, unit.0.clone()))
                .map(Self)
                .map_err(to_py),
        }
    }

    fn __truediv__(&self, rhs: Operand<'_>) -> PyResult<Self> {
        match rhs {
            Operand::Quantity(q) => self.0.try_div(&q.0).map(Self).map_err(to_py),
            Operand::Number(n) => self.0.try_div_scalar(n).map(Self).map_err(to_py),
            Operand::Unit(unit) => self
                .0
                .try_div(&Quantity::new(1.0, unit.0.clone()))
                .map(Self)
                .map_err(to_py),
        }
    }

    fn __rmul__(&self, lhs: f64) -> PyResult<Self> {
        self.0.try_mul_scalar(lhs).map(Self).map_err(to_py)
    }

    fn __rtruediv__(&self, lhs: f64) -> PyResult<Self> {
        self.0.try_scalar_div(lhs).map(Self).map_err(to_py)
    }

    fn __neg__(&self) -> PyResult<Self> {
        self.0.try_neg().map(Self).map_err(to_py)
    }

    /// Whether `self` and `other` are physically equal within the tolerances. False for quantities
    /// that do not compare.
    #[pyo3(signature = (other, *, rel_tol = 1e-9, abs_tol = 0.0))]
    fn is_close(&self, other: &Self, rel_tol: f64, abs_tol: f64) -> bool {
        self.0.is_close(&other.0, rel_tol, abs_tol)
    }

    /// -1, 0, or 1 as `self` is physucally less than, equal to, or greater than `other`; `None`
    /// when they do not compare (incompatible dimensions, a reading and a difference, NaN).
    fn physical_cmp(&self, other: &Self) -> Option<i8> {
        self.0.physical_cmp(&other.0).map(|cmp| match cmp {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        })
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Quantity('{}')", self.0)
    }

    /// `format(q, spec)`: the magnitude formatted with `spec` as a float, then the unit; a `#`
    /// in `spec` shows the unit in its pretty form.
    fn __format__(&self, py: Python<'_>, spec: &str) -> PyResult<String> {
        let magnitude = py
            .import("builtins")?
            .call_method1("format", (self.magnitude(), spec))?
            .extract::<String>()?;
        let unit = match self.0.unit() {
            Unit::Delta(d) if d.factors().is_empty() => "".into(),
            unit => {
                if spec.contains('#') {
                    format!(" {unit:#}")
                } else {
                    format!(" {unit}")
                }
            }
        };
        Ok(format!("{magnitude}{unit}"))
    }
}

/// Fills the `inchworm_core.quantities` submodule.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyQuantity>()?;
    m.add("QuantityError", m.py().get_type::<PyQuantityError>())?;
    Ok(())
}
