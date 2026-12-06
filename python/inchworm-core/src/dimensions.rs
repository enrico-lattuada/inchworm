//! Bindings for `inchworm-dimensions`: `Dimension`, `DimensionRegistry`, and `DimensionError`.

use std::sync::Arc;

use inchworm_dimensions::{Compatibility, DimRegistry, Dimension, DimensionError, Exp};
use pyo3::{exceptions::PyValueError, prelude::*};

mod exceptions {
    use pyo3::{create_exception, exceptions::PyValueError};
    create_exception!(
        inchworm_dimensions, // module
        DimensionError,      // RustName
        PyValueError,        // Base
        // doc
        "A dimension operation failed: an unknown name, a parse error, a cycle, ..."
    );
}
use exceptions::DimensionError as PyDimensionError;

/// The Python exception for `err`.
pub(crate) fn to_py(err: DimensionError) -> PyErr {
    PyDimensionError::new_err(err.to_string())
}

/// A physical dimension: `length`, `length/time`, `energy`.
#[pyclass(name = "Dimension", module = "inchworm_dimensions", frozen, eq, hash)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyDimension(pub Dimension);

#[pymethods]
impl PyDimension {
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
        format!("Dimension('{}')", self.0)
    }

    /// How `self` relates to `other`: `"full"`, `"partial"`, or `"incompatible"`
    fn compatibility(&self, other: &Self) -> &'static str {
        // TODO: replace with Enum
        match self.0.compatibility(&other.0) {
            Compatibility::Full => "full",
            Compatibility::Partial => "partial",
            Compatibility::Incompatible => "incompatible",
        }
    }
}

/// A registry of named dimensions. It can be shared with unit registries built on it, after which
/// it no longer accepts new dimensions.
#[pyclass(name = "DimensionRegistry", module = "inchworm_dimensions")]
pub struct PyDimRegistry(pub(crate) Arc<DimRegistry>);

#[pymethods]
impl PyDimRegistry {
    #[new]
    fn new(name: &str) -> Self {
        Self(Arc::new(DimRegistry::new(name)))
    }

    #[staticmethod]
    fn standard() -> Self {
        Self(Arc::new(DimRegistry::standard()))
    }

    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    #[pyo3(signature = (name, symbol=None))]
    fn add_base(&mut self, name: &str, symbol: Option<&str>) -> PyResult<PyDimension> {
        self.registry_mut()?
            .add_base(name, symbol)
            .map(PyDimension)
            .map_err(to_py)
    }

    fn add_derived(&mut self, name: &str, definition: &str) -> PyResult<PyDimension> {
        self.registry_mut()?
            .add_derived_expr(name, definition)
            .map(PyDimension)
            .map_err(to_py)
    }

    fn parse(&self, expr: &str) -> PyResult<PyDimension> {
        self.0.parse(expr).map(PyDimension).map_err(to_py)
    }

    fn get(&self, name: &str) -> Option<PyDimension> {
        self.0.get(name).map(PyDimension)
    }
}

impl PyDimRegistry {
    /// The registry, mutably: only while no unit registry shares it.
    fn registry_mut(&mut self) -> PyResult<&mut DimRegistry> {
        let name = self.name().to_string();
        Arc::get_mut(&mut self.0).ok_or_else(|| {
            PyDimensionError::new_err(format!(
                "dimension registry `{name}` is shared by a unit registry; \
                add dimensions before building units on it"
            ))
        })
    }
}

/// Fills the `inchworm_core.dimensions` submodule.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDimension>()?;
    m.add_class::<PyDimRegistry>()?;
    m.add("DimensionError", m.py().get_type::<PyDimensionError>())?;
    Ok(())
}
