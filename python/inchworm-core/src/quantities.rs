//! Bindings for `inchworm-quantities`: `Quantity`, `QuantityError`, the global compatibility
//! policy, and the scope variable behind `allow`.

use std::cmp::Ordering;

use inchworm_quantities::{CompatPolicy, Quantity, QuantityError, global_policy};
use inchworm_units::Unit;
use pyo3::{prelude::*, sync::PyOnceLock, types::IntoPyDict};

use crate::{
    dimensions::PyCompatPolicy,
    units::{PySystem, PyUnit, PyUnitRegistry, UnitLike, get_default_registry},
};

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

/// The `ContextVar` holding the rules of the `allow` scopes active in the current context, as one
/// `CompatPolicy`, or `None` outside any scope.
static SCOPE: PyOnceLock<Py<PyAny>> = PyOnceLock::new();

/// The scope `ContextVar`, created on first use.
fn scope_var(py: Python<'_>) -> PyResult<&Bound<'_, PyAny>> {
    let var = SCOPE.get_or_try_init(py, || {
        let kwargs = [("default", py.None())].into_py_dict(py)?;
        let var = py
            .import("contextvars")?
            .getattr("ContextVar")?
            .call(("inchworm_scope_policy",), Some(&kwargs))?;
        Ok::<_, PyErr>(var.unbind())
    })?;
    Ok(var.bind(py))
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
    fn new(py: Python<'_>, magnitude: f64, unit: UnitLike<'_>) -> PyResult<Self> {
        Ok(Self(Quantity::new(magnitude, unit.resolve(py)?)))
    }

    /// The quantity a text describes: a magnitude, a space, then a unit (`"9.81 m/s^2"`), in
    /// `registry`, or else in the default registry.
    #[staticmethod]
    #[pyo3(signature = (text, *, registry = None))]
    fn parse(py: Python<'_>, text: &str, registry: Option<Py<PyUnitRegistry>>) -> PyResult<Self> {
        let registry = match registry {
            Some(registry) => registry,
            None => get_default_registry(py)?,
        };
        Quantity::parse(&registry.borrow(py).0, text)
            .map(Self)
            .map_err(to_py)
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

    /// This quantity in `unit`, a unit or the name of one in the default registry: `5 km` to `m`
    /// is `5000 m`. Partially compatible units convert if `policy` permits them; without one, if
    /// the global policy or an active `allow` scope does.
    #[pyo3(signature = (unit, *, policy = None))]
    fn to(
        &self,
        py: Python<'_>,
        unit: UnitLike<'_>,
        policy: Option<&PyCompatPolicy>,
    ) -> PyResult<Self> {
        let unit = unit.resolve(py)?;
        let policy = policy_or_effective(py, policy)?;
        self.0.to_with(&unit, &policy).map(Self).map_err(to_py)
    }

    /// `self + rhs`, with `policy`, if given, replacing the global policy and the active scopes.
    #[pyo3(signature = (rhs, *, policy = None))]
    fn add(&self, py: Python<'_>, rhs: &Self, policy: Option<&PyCompatPolicy>) -> PyResult<Self> {
        let policy = policy_or_effective(py, policy)?;
        self.0
            .try_add_with(&rhs.0, &policy)
            .map(Self)
            .map_err(to_py)
    }

    fn __add__(&self, py: Python<'_>, rhs: &Self) -> PyResult<Self> {
        self.add(py, rhs, None)
    }

    /// `self - rhs`, with `policy`, if given, replacing the global policy and the active scopes.
    #[pyo3(signature = (rhs, *, policy = None))]
    fn sub(&self, py: Python<'_>, rhs: &Self, policy: Option<&PyCompatPolicy>) -> PyResult<Self> {
        let policy = policy_or_effective(py, policy)?;
        self.0
            .try_sub_with(&rhs.0, &policy)
            .map(Self)
            .map_err(to_py)
    }

    fn __sub__(&self, py: Python<'_>, rhs: &Self) -> PyResult<Self> {
        self.sub(py, rhs, None)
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

    /// -1, 0, or 1 as `self` is physically less than, equal to, or greater than `other`; `None`
    /// when they do not compare (incompatible dimensions, a reading and a difference, NaN).
    fn physical_cmp(&self, other: &Self) -> Option<i8> {
        self.0.physical_cmp(&other.0).map(|cmp| match cmp {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        })
    }

    /// This quantity in `system`'s units. A reading is returned unchanged.
    fn to_system(&self, system: &PySystem) -> PyResult<Self> {
        self.0.to_system(&system.0).map(Self).map_err(to_py)
    }

    /// This quantity in `system`'s preferred unit for its dimension, or unchanged if there is
    /// none. A reading is returned unchanged.
    fn to_preferred(&self, system: &PySystem) -> PyResult<Self> {
        self.0.to_preferred(&system.0).map(Self).map_err(to_py)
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

    /// `self`: a quantity is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a quantity is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }
}

/// `policy` if given; otherwise the global policy plus the rules of the active scopes.
fn policy_or_effective(py: Python<'_>, policy: Option<&PyCompatPolicy>) -> PyResult<CompatPolicy> {
    if let Some(policy) = policy {
        return Ok(policy.0.clone());
    }
    let mut effective = global_policy();
    let scope = scope_var(py)?.call_method0("get")?;
    if let Ok(scope) = scope.cast::<PyCompatPolicy>() {
        effective.extend(scope.get().0.rules().iter().cloned());
    }
    Ok(effective)
}

/// Sets the process-wide compatibility policy and returns the previous one. An application
/// setting: libraries should use `allow` or `policy=` instead.
#[pyfunction]
fn set_global_policy(policy: &PyCompatPolicy) -> PyCompatPolicy {
    PyCompatPolicy(inchworm_quantities::set_global_policy(policy.0.clone()))
}

/// The process-wide compatibility policy (strict until set).
#[pyfunction(name = "global_policy")]
fn py_global_policy() -> PyCompatPolicy {
    PyCompatPolicy(global_policy())
}

/// Fills the `inchworm_core.quantities` submodule.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("_scope_policy", scope_var(m.py())?)?;
    for function in [
        wrap_pyfunction!(set_global_policy, m)?,
        wrap_pyfunction!(py_global_policy, m)?,
    ] {
        // PyO3 names the defining module, our `quantities` submodule; report the public
        // package instead, as the classes do with `module = "inchworm_quantities"`.
        function.setattr("__module__", "inchworm_quantities")?;
        m.add_function(function)?;
    }
    m.add_class::<PyQuantity>()?;
    m.add("QuantityError", m.py().get_type::<PyQuantityError>())?;
    Ok(())
}
