//! Bindings for `inchworm-dimensions`: `CompatRule`, `CompatPolicy`, `Dimension`,
//! `DimensionRegistry`, and `DimensionError`.

use std::{path::PathBuf, sync::Arc};

use inchworm_dimensions::{
    CompatPolicy, CompatRule, Compatibility, DimRegistry, Dimension, DimensionError, Exp,
};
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
    match err {
        DimensionError::Io { path, source } => crate::io_error_to_py(path, source),
        err => PyDimensionError::new_err(err.to_string()),
    }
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

    /// `self`: a dimension is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a dimension is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }
}

/// One permission to treat partially compatible dimensions as compatible.
#[pyclass(name = "CompatRule", module = "inchworm_dimensions", frozen)]
pub struct PyCompatRule(pub CompatRule);

/// The Python expression that builds `rule`.
fn rule_repr(rule: &CompatRule) -> String {
    match rule {
        CompatRule::Pair(a, b) => {
            format!("CompatRule.pair(Dimension('{a}'), Dimension('{b}'))")
        }
        CompatRule::AllPartial => "CompatRule.all_partial()".into(),
        rule => format!("{rule:?}"),
    }
}

#[pymethods]
impl PyCompatRule {
    /// Permits `a` and `b`, in either order. A pair that is not partially compatible permits
    /// nothing.
    #[staticmethod]
    fn pair(a: &PyDimension, b: &PyDimension) -> Self {
        Self(CompatRule::Pair(a.0.clone(), b.0.clone()))
    }

    /// Permits every partially compatible pair. Discouraged: it also mixes pairs never meant to
    /// mix.
    #[staticmethod]
    fn all_partial() -> Self {
        Self(CompatRule::AllPartial)
    }

    fn __repr__(&self) -> String {
        rule_repr(&self.0)
    }

    /// `self`: a rule is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a rule is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }
}

/// Which partially compatible dimensions may be treated as compatible: a set of rules.
/// `CompatPolicy()`, with no rules, is strict.
#[pyclass(name = "CompatPolicy", module = "inchworm_dimensions", frozen)]
pub struct PyCompatPolicy(pub CompatPolicy);

#[pymethods]
impl PyCompatPolicy {
    #[new]
    #[pyo3(signature = (*rules))]
    fn new(rules: Vec<PyRef<'_, PyCompatRule>>) -> Self {
        let mut policy = CompatPolicy::strict();
        policy.extend(rules.iter().map(|rule| rule.0.clone()));
        Self(policy)
    }

    /// This policy with `rule` added; `self` is unchanged.
    fn allow(&self, rule: &PyCompatRule) -> Self {
        Self(self.0.clone().allow(rule.0.clone()))
    }

    /// The rules, in the order they were added.
    #[getter]
    fn rules(&self) -> Vec<PyCompatRule> {
        self.0
            .rules()
            .iter()
            .map(|rule| PyCompatRule(rule.clone()))
            .collect()
    }

    /// Whether `a` and `b` may be treated as compatible: always when fully compatible, never when
    /// incompatible, and when partially compatible, if a rule permits them.
    fn permits(&self, a: &PyDimension, b: &PyDimension) -> bool {
        self.0.permits(&a.0, &b.0)
    }

    fn __repr__(&self) -> String {
        let reprs = self
            .0
            .rules()
            .iter()
            .map(rule_repr)
            .collect::<Vec<String>>();
        format!("CompatPolicy({})", reprs.join(", "))
    }

    /// `self`: a policy is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a policy is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }
}

/// What a dimension is defined as: a dimension already built, or an expression.
#[derive(FromPyObject)]
enum DimensionDefinition<'py> {
    Dimension(PyRef<'py, PyDimension>),
    Expr(String),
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

    /// A fresh copy of the standard dimensions: the ISQ bases, common named derived dimensions,
    /// and plane and solid angle as dimensionless kinds.
    #[staticmethod]
    fn standard() -> Self {
        Self(Arc::new(DimRegistry::standard()))
    }

    /// The registry's name.
    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    /// Adds a base dimension, with an optional symbol, and returns it. Fails once a unit registry
    /// shares this registry.
    #[pyo3(signature = (name, symbol=None))]
    fn add_base(&mut self, name: &str, symbol: Option<&str>) -> PyResult<PyDimension> {
        self.registry_mut()?
            .add_base(name, symbol)
            .map(PyDimension)
            .map_err(to_py)
    }

    /// Adds a dimension defined by existing ones, as a `Dimension` or an expression
    /// (`"length / time"`), and returns it. Fails once a unit registry shares this registry.
    fn add_derived(
        &mut self,
        name: &str,
        definition: DimensionDefinition<'_>,
    ) -> PyResult<PyDimension> {
        let registry = self.registry_mut()?;
        match definition {
            DimensionDefinition::Dimension(d) => registry.add_derived(name, &d.0),
            DimensionDefinition::Expr(e) => registry.add_derived_expr(name, &e),
        }
        .map(PyDimension)
        .map_err(to_py)
    }

    /// Adds a named dimensionless kind (`plane_angle` as `"length / length"`), kept apart from
    /// plain numbers and from other kinds, and returns it. Fails once a unit registry shares this
    /// registry.
    fn add_dimensionless(
        &mut self,
        name: &str,
        definition: DimensionDefinition<'_>,
    ) -> PyResult<PyDimension> {
        let registry = self.registry_mut()?;
        match definition {
            DimensionDefinition::Dimension(d) => registry.add_dimensionless(name, &d.0),
            DimensionDefinition::Expr(e) => registry.add_dimensionless_expr(name, &e),
        }
        .map(PyDimension)
        .map_err(to_py)
    }

    /// Adds `alias` as another name of the dimension `target`. Fails once a unit registry shares
    /// this registry.
    fn add_alias(&mut self, alias: &str, target: &str) -> PyResult<()> {
        self.registry_mut()?.add_alias(alias, target).map_err(to_py)
    }

    /// The dimension an expression describes: `"mass * length / time^2"`.
    fn parse(&self, expr: &str) -> PyResult<PyDimension> {
        self.0.parse(expr).map(PyDimension).map_err(to_py)
    }

    /// The dimension named `name`, or `None`.
    fn get(&self, name: &str) -> Option<PyDimension> {
        self.0.get(name).map(PyDimension)
    }

    /// Removes the dimension named `name` (or the alias) and returns it, or `None` if there is
    /// none. Fails if other definitions depend on it, or once a unit registry shares this
    /// registry.
    fn remove(&mut self, name: &str) -> PyResult<Option<PyDimension>> {
        self.registry_mut()?
            .remove(name)
            .map(|d| d.map(PyDimension))
            .map_err(to_py)
    }

    /// A registry built from TOML definitions.
    #[staticmethod]
    fn from_toml(text: &str) -> PyResult<Self> {
        DimRegistry::from_toml_str(text)
            .map(|registry| Self(Arc::new(registry)))
            .map_err(to_py)
    }

    /// A registry built from the TOML definitions in the file at `path`.
    #[staticmethod]
    fn from_toml_file(path: PathBuf) -> PyResult<Self> {
        DimRegistry::from_toml_file(path.as_path())
            .map(|registry| Self(Arc::new(registry)))
            .map_err(to_py)
    }
}

impl PyDimRegistry {
    /// The registry, mutably: only while no unit registry shares it.
    fn registry_mut(&mut self) -> PyResult<&mut DimRegistry> {
        let name = self.name().to_string();
        Arc::get_mut(&mut self.0).ok_or_else(|| {
            PyDimensionError::new_err(format!(
                "dimension registry `{name}` is shared by a unit registry; \
                define dimensions before building units on it"
            ))
        })
    }
}

/// Fills the `inchworm_core.dimensions` submodule.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDimension>()?;
    m.add_class::<PyCompatRule>()?;
    m.add_class::<PyCompatPolicy>()?;
    m.add_class::<PyDimRegistry>()?;
    m.add("DimensionError", m.py().get_type::<PyDimensionError>())?;
    Ok(())
}
