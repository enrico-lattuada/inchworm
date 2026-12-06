//! Bindings of `inchworm-units`: `Unit`, `UnitRegistry`, `Converter`, and `UnitError`.

use std::sync::Arc;

use inchworm_dimensions::Exp;
use inchworm_units::{Converter, Unit, UnitError, UnitRegistry};
use pyo3::{exceptions::PyValueError, prelude::*};

use crate::dimensions::{PyDimRegistry, PyDimension};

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

    #[getter]
    fn dimension(&self) -> PyDimension {
        PyDimension(self.0.dimension().clone())
    }

    /// The converter from `self` to `target`.
    fn converter_to(&self, target: &Self) -> PyResult<PyConverter> {
        self.0
            .converter_to(&target.0)
            .map(PyConverter)
            .map_err(to_py)
    }
}

#[pyclass(name = "Converter", module = "inchworm_units", frozen)]
pub struct PyConverter(pub Converter);

#[pymethods]
impl PyConverter {
    fn apply(&self, x: f64) -> f64 {
        self.0.apply(x)
    }

    #[getter]
    fn is_linear(&self) -> bool {
        self.0.is_linear()
    }
}

#[pyclass(name = "UnitRegistry", module = "inchworm_units")]
pub struct PyUnitRegistry(pub UnitRegistry);

#[pymethods]
impl PyUnitRegistry {
    #[new]
    fn new(name: &str, dims: PyRef<'_, PyDimRegistry>) -> Self {
        Self(UnitRegistry::new(name, Arc::clone(&dims.0)))
    }

    #[staticmethod]
    fn standard() -> Self {
        Self(UnitRegistry::standard())
    }

    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    fn parse(&self, expr: &str) -> PyResult<PyUnit> {
        self.0.parse(expr).map(PyUnit).map_err(to_py)
    }

    fn get(&self, ident: &str) -> Option<PyUnit> {
        self.0.get(ident).map(PyUnit)
    }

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
