//! Bindings for `inchworm-units`: `Unit`, `UnitRegistry`, `Converter`, and `UnitError`.

use std::sync::Arc;

use inchworm_dimensions::{CompatPolicy, Exp};
use inchworm_units::{Converter, Unit, UnitError, UnitRegistry};
use pyo3::{exceptions::PyValueError, prelude::*};

use crate::dimensions::{PyCompatPolicy, PyDimRegistry, PyDimension};

mod exceptions {
    use pyo3::{create_exception, exceptions::PyValueError};
    create_exception!(
        inchworm_units,
        UnitError,
        PyValueError,
        "A unit operation failed: an unknown unit, a parse error, incompatible dimensions, ..."
    );
}
use exceptions::UnitError as PyUnitError;

/// The Python exception for `err`.
pub(crate) fn to_py(err: UnitError) -> PyErr {
    match err {
        UnitError::Dimension(err) => crate::dimensions::to_py(err),
        err => PyUnitError::new_err(err.to_string()),
    }
}

/// A unit. Made by a `UnitRegistry`; combine units with `*`, `/`, and `**`.
#[pyclass(name = "Unit", module = "inchworm_units", frozen, eq, hash)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyUnit(pub Unit);

#[pymethods]
impl PyUnit {
    fn __mul__(&self, rhs: &Self) -> PyResult<Self> {
        self.0.try_mul(&rhs.0).map(Self).map_err(to_py)
    }

    fn __truediv__(&self, rhs: &Self) -> PyResult<Self> {
        self.0.try_div(&rhs.0).map(Self).map_err(to_py)
    }

    fn __pow__(&self, exp: i64, modulo: Option<i64>) -> PyResult<Self> {
        if modulo.is_some() {
            return Err(PyValueError::new_err(
                "pow() with a modulus is not supported",
            ));
        }
        self.0.try_pow(Exp::int(exp)).map(Self).map_err(to_py)
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Unit('{}')", self.0)
    }

    /// The unit's dimension.
    #[getter]
    fn dimension(&self) -> PyDimension {
        PyDimension(self.0.dimension().clone())
    }

    /// The converter from `self` to `target`. Partially compatible units convert only if `policy`
    /// permits them; strict by default.
    #[pyo3(signature = (target, *, policy = None))]
    fn converter_to(
        &self,
        target: &Self,
        policy: Option<&PyCompatPolicy>,
    ) -> PyResult<PyConverter> {
        let strict = CompatPolicy::strict();
        let policy = policy.map_or(&strict, |policy| &policy.0);
        self.0
            .converter_to_with(&target.0, policy)
            .map(PyConverter)
            .map_err(to_py)
    }
}

/// A conversion from one unit to another, made by `Unit.converter_to`.
#[pyclass(name = "Converter", module = "inchworm_units", frozen)]
pub struct PyConverter(pub Converter);

#[pymethods]
impl PyConverter {
    /// `x`, a magnitude in the source unit, converted to the target unit.
    fn apply(&self, x: f64) -> f64 {
        self.0.apply(x)
    }

    /// Whether the conversion is a pure scale (`km` to `m`), with no offset (`°C` to `K`).
    #[getter]
    fn is_linear(&self) -> bool {
        self.0.is_linear()
    }
}

/// A registry of named units, built on a `DimensionRegistry` that it shares.
#[pyclass(name = "UnitRegistry", module = "inchworm_units")]
pub struct PyUnitRegistry(pub UnitRegistry);

#[pymethods]
impl PyUnitRegistry {
    #[new]
    fn new(name: &str, dims: PyRef<'_, PyDimRegistry>) -> Self {
        Self(UnitRegistry::new(name, Arc::clone(&dims.0)))
    }

    /// A fresh standard registry: SI units with all SI prefixes, non-SI units accepted for use
    /// with the SI, common US customary units, CGS mechanical units, and the Celsius, Fahrenheit,
    /// and Rankine scales.
    #[staticmethod]
    fn standard() -> Self {
        Self(UnitRegistry::standard())
    }

    /// The registry's name.
    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    /// The unit an expression describes: `"km/h"`, `"kg m^2 / s^2"`.
    fn parse(&self, expr: &str) -> PyResult<PyUnit> {
        self.0.parse(expr).map(PyUnit).map_err(to_py)
    }

    /// The unit with this name, symbol, or alias (`meter`, `m`, `km`), or `None`.
    fn get(&self, ident: &str) -> Option<PyUnit> {
        self.0.get(ident).map(PyUnit)
    }

    /// The dimension registry this registry is built on (shared, not copied).
    #[getter]
    fn dims(&self) -> PyDimRegistry {
        PyDimRegistry(Arc::clone(self.0.shared_dims()))
    }
}

/// Fills the `inchworm_core.units` submodule.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyUnit>()?;
    m.add_class::<PyConverter>()?;
    m.add_class::<PyUnitRegistry>()?;
    m.add("UnitError", m.py().get_type::<PyUnitError>())?;
    Ok(())
}
