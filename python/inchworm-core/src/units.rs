//! Bindings for `inchworm-units`: `Unit`, `UnitRegistry`, `Converter`, and `UnitError`.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use inchworm_dimensions::{CompatPolicy, Exp};
use inchworm_units::{
    BaseDef, Converter, DeltaUnit, DerivedDef, PointDef, Scale, ScaleDef, System, Unit, UnitError,
    UnitRegistry,
};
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
        UnitError::Io { path, source } => crate::io_error_to_py(path, source),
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

    /// `self`: a unit is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a unit is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }

    /// Pickles the unit as its text and its registry's name and version: the registry itself stays
    /// in this process, and the text is parsed in the default registry of the process that
    /// unpickles it. Fails for a unit that the default registry of this process would not read
    /// back, such as one of another registry.
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, PickledUnit)> {
        let text = self.0.to_string();
        let registry = match self.0.registry_id() {
            None => None,
            Some(_) => {
                let default = get_default_registry(py)?;
                let default = &default.borrow(py).0;
                if !default.parse(&text).is_ok_and(|unit| unit == self.0) {
                    return Err(PyUnitError::new_err(format!(
                        "cannot pickle the unit `{text}`: the default registry, in which it would \
                        be unpickled, does not read `{text}` as this unit; for a unit of another \
                        registry, make that registry the default with set_default_registry"
                    )));
                }
                Some((default.name().to_owned(), default.version().to_owned()))
            }
        };
        let unpickle = py.import("inchworm_units")?.getattr("_unpickle_unit")?;
        Ok((unpickle, (text, registry)))
    }
}

/// What a pickled unit holds: its text and the name and version of its registry, or `None` for a
/// unit of no registry (`1`).
type PickledUnit = (String, Option<(String, String)>);

/// The unit that `Unit.__reduce__` pickled, parsed in the default registry, which must have the
/// name of the unit's registry. Pickles refer to this function by name: renaming it, or changing
/// its parameters, makes existing pickles unreadable.
#[pyfunction]
#[pyo3(name = "_unpickle_unit")]
fn unpickle_unit(
    py: Python<'_>,
    text: &str,
    registry: Option<(String, String)>,
) -> PyResult<PyUnit> {
    let default = get_default_registry(py)?;
    let default = &default.borrow(py).0;
    let Some((name, version)) = registry else {
        return default.parse(text).map(PyUnit).map_err(to_py);
    };
    let registries = format!(
        "it was pickled with registry `{name}` (version {version}), and the default registry is \
         `{}` (version {})",
        default.name(),
        default.version()
    );
    if name != default.name() {
        return Err(PyUnitError::new_err(format!(
            "cannot unpickle the unit `{text}`: {registries}; make the same registry the default \
            with set_default_registry"
        )));
    }
    default.parse(text).map(PyUnit).map_err(|err| {
        PyUnitError::new_err(format!(
            "cannot unpickle the unit `{text}`: {err}; {registries}"
        ))
    })
}

/// A scale: a unit and the position of its zero, such as altitude above sea level in metres.
/// Made by a `UnitRegistry`. A scale is either a root, with a zero of its own, or it places its
/// zero on a `reference` scale, at the value `zero`.
#[pyclass(name = "Scale", module = "inchworm_units", frozen, eq, hash)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyScale(pub Scale);

#[pymethods]
impl PyScale {
    /// The scale's name.
    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    /// The scale's symbol.
    #[getter]
    fn symbol(&self) -> &str {
        self.0.symbol()
    }

    /// The unit of a difference between two values on this scale.
    #[getter]
    fn unit(&self) -> PyUnit {
        PyUnit(Unit::Delta(self.0.unit().clone()))
    }

    /// The dimension of the scale's unit.
    #[getter]
    fn dimension(&self) -> PyDimension {
        PyDimension(self.0.dimension().clone())
    }

    /// The scale this one places its zero on; `None` for a root.
    #[getter]
    fn reference(&self) -> Option<PyScale> {
        self.0.reference().map(PyScale)
    }

    /// The value on the `reference` scale, in the reference's unit, at this scale's zero; `None`
    /// for a root.
    #[getter]
    fn zero(&self) -> Option<f64> {
        self.0.zero()
    }

    /// Whether this scale has a zero of its own, placed on no other scale.
    #[getter]
    fn is_root(&self) -> bool {
        self.0.is_root()
    }

    /// Whether the two scales place their zeros, directly or through other scales, on the same
    /// root, so that where one zero lies relative to the other is known.
    fn is_related_to(&self, other: &Self) -> bool {
        self.0.is_related_to(&other.0)
    }

    /// The converter from a value on this scale to the value of the same position on `target`.
    /// Fails if the two scales are not related, whatever their units.
    fn converter_to(&self, target: &Self) -> PyResult<PyConverter> {
        self.0
            .converter_to(&target.0)
            .map(PyConverter)
            .map_err(to_py)
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Scale('{}')", self.0)
    }

    /// `self`: a scale is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a scale is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }

    /// Pickles the scale as its name and its registry's name and version: the registry itself
    /// stays in this process, and the name is read in the default registry of the process that
    /// unpickles it. The name, not the symbol: it is what the registry files the scale under.
    /// Fails for a scale that the default registry of this process would not read back, such as
    /// one of another registry.
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyAny>, PickledScale)> {
        let name = self.0.name().to_owned();
        let default = get_default_registry(py)?;
        let default = &default.borrow(py).0;
        if !default
            .parse_scale(&name)
            .is_ok_and(|scale| scale == self.0)
        {
            return Err(PyUnitError::new_err(format!(
                "cannot pickle the scale `{name}`: the default registry, in which it would \
                be unpickled, does not read `{name}` as this scale; for a scale of another \
                registry, make that registry the default with set_default_registry"
            )));
        }
        let registry = (default.name().to_owned(), default.version().to_owned());
        let unpickle = py.import("inchworm_units")?.getattr("_unpickle_scale")?;
        Ok((unpickle, (name, registry)))
    }
}

/// What a pickled scale holds: its name and the name and version of its registry.
type PickledScale = (String, (String, String));

/// The scale that `Scale.__reduce__` pickled, read in the default registry, which must have the
/// name of the scale's registry. Pickles refer to this function by name: renaming it, or changing
/// its parameters, makes existing pickles unreadable.
#[pyfunction]
#[pyo3(name = "_unpickle_scale")]
fn unpickle_scale(py: Python<'_>, name: &str, registry: (String, String)) -> PyResult<PyScale> {
    let default = get_default_registry(py)?;
    let default = &default.borrow(py).0;
    let (registry_name, version) = registry;
    let registries = format!(
        "it was pickled with registry `{registry_name}` (version {version}), and \
        the default registry is `{}` (version {})",
        default.name(),
        default.version()
    );
    if registry_name != default.name() {
        return Err(PyUnitError::new_err(format!(
            "cannot unpickle the scale `{name}`: {registries}; make the same registry the default \
            with set_default_registry"
        )));
    }
    default.parse_scale(name).map(PyScale).map_err(|err| {
        PyUnitError::new_err(format!(
            "cannot unpickle the scale `{name}`: {err}; {registries}"
        ))
    })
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

    /// Whether the conversion is a factor only (`km` to `m`), with no offset (`°C` to `K`).
    #[getter]
    fn is_linear(&self) -> bool {
        self.0.is_linear()
    }

    /// `self`: a converter is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a converter is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }
}

/// What a derived unit is defined as: a unit already built, or an expression.
#[derive(FromPyObject)]
enum UnitDefinition<'py> {
    Unit(PyRef<'py, PyUnit>),
    Expr(String),
}

/// `strings` as string slices, for the Rust definition builders.
fn strs(strings: &[String]) -> Vec<&str> {
    strings.iter().map(String::as_str).collect()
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

    /// The system named `name`, or `None`.
    fn system(&self, name: &str) -> Option<PySystem> {
        self.0.system(name).cloned().map(PySystem)
    }

    /// Adds `system`, which `system(name)` then finds. Fails if its name is taken, or if its units
    /// are not one per axis of irreducible dimensions and its preferred units one per dimension.
    fn add_system(&mut self, system: &PySystem) -> PyResult<()> {
        self.0.add_system(system.0.clone()).map_err(to_py)
    }

    /// The default system (SI in the standard registry), or `None`.
    #[getter]
    fn default_system(&self) -> Option<PySystem> {
        self.0.default_system().cloned().map(PySystem)
    }

    /// Makes the system named `name` the default one.
    fn set_default_system(&mut self, name: &str) -> PyResult<()> {
        self.0.set_default_system(name).map_err(to_py)
    }

    /// Adds the base unit of `dimension` (`meter`, `m` for length) and returns it. `prefixes`
    /// names the prefix families it takes; `prefixed` registers a prefixed form as the base
    /// (`kilogram` for `gram` with `prefixed="kilo"`), and `prefixes` and `aliases` then apply to
    /// the unit named here.
    #[pyo3(
        signature = (name, symbol, dimension, *, prefixes = Vec::new(), prefixed = None, aliases = Vec::new()),
        text_signature = "($self, name, symbol, dimension, *, prefixes=(), prefixed=None, aliases=())"
    )]
    fn add_base(
        &mut self,
        name: &str,
        symbol: &str,
        dimension: &PyDimension,
        prefixes: Vec<String>,
        prefixed: Option<&str>,
        aliases: Vec<String>,
    ) -> PyResult<PyUnit> {
        let mut def = BaseDef::new(name, symbol, &dimension.0).prefixes(&strs(&prefixes));
        if let Some(prefix) = prefixed {
            def = def.prefixed(prefix);
        }
        for alias in &aliases {
            def = def.alias(alias);
        }
        self.0
            .add_base(def)
            .map(|unit| PyUnit(Unit::Delta(unit)))
            .map_err(to_py)
    }

    /// Adds a unit defined as `factor` times `definition`, a `Unit` or an expression (`"kg*m/s^2"`,
    /// `"201.168 m"`), and returns it.
    #[pyo3(
        signature = (name, symbol, definition, *, factor = 1.0, prefixes = Vec::new(), aliases = Vec::new()),
        text_signature = "($self, name, symbol, definition, *, factor=1.0, prefixes=(), aliases=())"
    )]
    fn add_derived(
        &mut self,
        name: &str,
        symbol: &str,
        definition: UnitDefinition<'_>,
        factor: f64,
        prefixes: Vec<String>,
        aliases: Vec<String>,
    ) -> PyResult<PyUnit> {
        let mut def = match &definition {
            UnitDefinition::Unit(unit) => {
                DerivedDef::new(name, symbol, delta(unit, "UnitRegistry.add_derived")?)
            }
            UnitDefinition::Expr(expr) => DerivedDef::from_expr(name, symbol, expr),
        }
        .factor(factor)
        .prefixes(&strs(&prefixes));
        for alias in &aliases {
            def = def.alias(alias);
        }
        self.0
            .add_derived(def)
            .map(|unit| PyUnit(Unit::Delta(unit)))
            .map_err(to_py)
    }

    /// Adds a point unit for readings on the scale of `delta`, with its zero at `offset` in
    /// `delta`'s units (`degC` on `K` at `273.15`), and returns it.
    #[pyo3(
        signature = (name, symbol, delta, offset, *, aliases = Vec::new()),
        text_signature = "($self, name, symbol, delta, offset, *, aliases=())"
    )]
    fn add_point(
        &mut self,
        name: &str,
        symbol: &str,
        delta: &PyUnit,
        offset: f64,
        aliases: Vec<String>,
    ) -> PyResult<PyUnit> {
        let mut def = PointDef::new(
            name,
            symbol,
            self::delta(delta, "UnitRegistry.add_point")?,
            offset,
        );
        for alias in &aliases {
            def = def.alias(alias);
        }
        self.0
            .add_point(def)
            .map(|unit| PyUnit(Unit::Point(unit)))
            .map_err(to_py)
    }

    /// Adds a prefix (`kilo`, `k`, `1e3`) to the prefix family `family`.
    fn add_prefix(&mut self, name: &str, symbol: &str, factor: f64, family: &str) -> PyResult<()> {
        self.0
            .add_prefix(name, symbol, factor, family)
            .map_err(to_py)
    }

    /// Adds a scale measured in `unit` and returns it. With `reference` and `zero`, its zero is
    /// at the value `zero` on `reference`, in the reference's unit (height above an airfield in
    /// `ft`, on altitude in `m` at `250`); with neither, it is a root, with a zero of its own.
    #[pyo3(
        signature = (name, symbol, unit, *, reference = None, zero = None, aliases = Vec::new()),
        text_signature = "($self, name, symbol, unit, *, reference=None, zero=None, aliases=())"
    )]
    fn add_scale(
        &mut self,
        name: &str,
        symbol: &str,
        unit: &PyUnit,
        reference: Option<&PyScale>,
        zero: Option<f64>,
        aliases: Vec<String>,
    ) -> PyResult<PyScale> {
        let unit = delta(unit, "UnitRegistry.add_scale")?;
        let def = match (reference, zero) {
            (None, None) => ScaleDef::root(name, symbol, unit),
            (Some(reference), Some(zero)) => ScaleDef::new(name, symbol, unit, &reference.0, zero),
            (Some(_), None) => {
                return Err(PyUnitError::new_err(format!(
                    "scale `{name}` has a `reference` and no `zero`: give both, or neither for a root"
                )));
            }
            (None, Some(_)) => {
                return Err(PyUnitError::new_err(format!(
                    "scale `{name}` has a `zero` and no `reference`: give both, or neither for a root"
                )));
            }
        };
        let def = aliases.iter().fold(def, |def, alias| def.alias(alias));
        self.0.add_scale(def).map(PyScale).map_err(to_py)
    }

    /// The scale with this name, symbol, or alias, or `None`. Looks among scales only: a unit
    /// is never returned.
    fn scale(&self, ident: &str) -> Option<PyScale> {
        self.0.scale(ident).map(PyScale)
    }

    /// The scale `name` names, by its name, symbol, or an alias. Fails for a unit or a unit
    /// expression, saying that it is a unit, and for any other text.
    fn parse_scale(&self, name: &str) -> PyResult<PyScale> {
        self.0.parse_scale(name).map(PyScale).map_err(to_py)
    }

    /// Removes the unit registered as `ident` (its name, symbol or an alias) and returns it, or
    /// `None` if there is none. Units obtained earlier keep working. Fails if units or systems
    /// depend on it.
    fn remove(&mut self, ident: &str) -> PyResult<Option<PyUnit>> {
        self.0
            .remove(ident)
            .map(|unit| unit.map(PyUnit))
            .map_err(to_py)
    }

    /// Removes the scale registered as `ident` (its name, symbol or an alias) and returns it, or
    /// `None` if there is none. Scales obtained earlier keep working. Fails if other scales are
    /// placed on it.
    fn remove_scale(&mut self, ident: &str) -> PyResult<Option<PyScale>> {
        self.0
            .remove_scale(ident)
            .map(|scale| scale.map(PyScale))
            .map_err(to_py)
    }

    /// A registry built from TOML definitions, on the dimensions of `dims` (shared).
    #[staticmethod]
    fn from_toml(text: &str, dims: PyRef<'_, PyDimRegistry>) -> PyResult<Self> {
        UnitRegistry::from_toml_str(text, Arc::clone(&dims.0))
            .map(Self)
            .map_err(to_py)
    }

    /// A registry built from the TOML definitions in the file at `path`, on the dimensions of
    /// `dims` (shared).
    #[staticmethod]
    fn from_toml_file(path: PathBuf, dims: PyRef<'_, PyDimRegistry>) -> PyResult<Self> {
        UnitRegistry::from_toml_file(path.as_path(), Arc::clone(&dims.0))
            .map(Self)
            .map_err(to_py)
    }
}

/// `unit` as a difference unit; `UnitError` for a point unit, which `what` cannot take.
fn delta<'a>(unit: &'a PyUnit, what: &str) -> PyResult<&'a DeltaUnit> {
    match &unit.0 {
        Unit::Delta(delta) => Ok(delta),
        point => Err(PyUnitError::new_err(format!(
            "`{what}` takes units of differences, not the point unit \
            `{point}`"
        ))),
    }
}

/// A unit system: units that replace the registry's base units on some axes (`cm` and `g` in
/// CGS), and preferred units to show results in (`erg` for energy in CGS). Checked when added
/// to a registry with `UnitRegistry.add_system`.
#[pyclass(name = "System", module = "inchworm_units", frozen)]
pub struct PySystem(pub System);

#[pymethods]
impl PySystem {
    #[new]
    #[pyo3(
        signature = (name, *, units = Vec::new(), preferred = Vec::new()),
        text_signature = "(name, *, units=(), preferred=())"
    )]
    fn new(
        name: &str,
        units: Vec<PyRef<'_, PyUnit>>,
        preferred: Vec<PyRef<'_, PyUnit>>,
    ) -> PyResult<Self> {
        let mut system = System::new(name);
        for unit in &units {
            system = system.unit(delta(unit, "System")?);
        }
        for unit in &preferred {
            system = system.preferred(delta(unit, "System")?);
        }
        Ok(Self(system))
    }

    /// The system's name.
    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    /// The units that replace base units, one per axis (e.g., `cm`, `g`, and `s` in CGS).
    #[getter]
    fn units(&self) -> Vec<PyUnit> {
        self.0
            .units()
            .iter()
            .map(|unit| PyUnit(Unit::Delta(unit.clone())))
            .collect()
    }

    /// The preferred units, one per dimension (e.g., `dyn` and `erg` in CGS).
    #[getter]
    fn preferred(&self) -> Vec<PyUnit> {
        self.0
            .preferred_units()
            .iter()
            .map(|unit| PyUnit(Unit::Delta(unit.clone())))
            .collect()
    }

    /// The preferred unit of `dimension`, or `None`. The match is exact: torque (`N·m/rad`) does
    /// not find the preferred unit of energy (`J`).
    fn preferred_for(&self, dimension: &PyDimension) -> Option<PyUnit> {
        self.0
            .preferred_for(&dimension.0)
            .map(|unit| PyUnit(Unit::Delta(unit.clone())))
    }

    /// `unit` in this system's units, and the factor converting 1 `unit` to it.
    fn reduce(&self, unit: &PyUnit) -> PyResult<(f64, PyUnit)> {
        let (factor, reduced) = self
            .0
            .reduce(delta(unit, "System.reduce")?)
            .map_err(to_py)?;
        Ok((factor, PyUnit(Unit::Delta(reduced))))
    }

    fn __repr__(&self) -> String {
        format!("System('{}')", self.0.name())
    }

    /// `self`: a system is immutable, so a copy can be the same object.
    fn __copy__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// `self`: a system is immutable, so a deep copy can be the same object.
    fn __deepcopy__<'py>(slf: PyRef<'py, Self>, _memo: &Bound<'py, PyAny>) -> PyRef<'py, Self> {
        slf
    }
}

/// The registry that unit names resolve in when no registry is given; `None` until first used or
/// set.
static DEFAULT_REGISTRY: Mutex<Option<Py<PyUnitRegistry>>> = Mutex::new(None);

/// The default registry: the one set with `set_default_registry`, or else a standard registry,
/// built on first use. Unit names given without a registry (`Quantity(2, "m")`) resolve in it.
#[pyfunction]
pub(crate) fn get_default_registry(py: Python<'_>) -> PyResult<Py<PyUnitRegistry>> {
    if let Some(registry) = DEFAULT_REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        return Ok(registry.clone_ref(py));
    }
    // Built with the lock released: creating a Python object can run arbitrary Python code,
    // which could call back in here.
    let standard = Py::new(py, PyUnitRegistry::standard())?;
    let mut default = DEFAULT_REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Ok(default.get_or_insert(standard).clone_ref(py))
}

/// Makes `registry` the default registry, in which unit names given without a registry resolve.
/// An application setting: libraries should pass their registry explicitly.
#[pyfunction]
fn set_default_registry(registry: Py<PyUnitRegistry>) {
    *DEFAULT_REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(registry);
}

/// A unit, or the name of one in the default registry (`"m"`, `"km/h"`).
#[derive(FromPyObject)]
pub(crate) enum UnitLike<'py> {
    Unit(PyRef<'py, PyUnit>),
    Name(String),
}

impl UnitLike<'_> {
    /// The unit, parsing a name in the default registry.
    pub(crate) fn resolve(self, py: Python<'_>) -> PyResult<Unit> {
        match self {
            Self::Unit(unit) => Ok(unit.0.clone()),
            Self::Name(name) => get_default_registry(py)?
                .borrow(py)
                .0
                .parse(&name)
                .map_err(to_py),
        }
    }
}

/// A scale, or the name of one in the default registry (`"alt"`).
#[derive(FromPyObject)]
pub(crate) enum ScaleLike<'py> {
    Scale(PyRef<'py, PyScale>),
    Name(String),
}

impl ScaleLike<'_> {
    /// The scale, reading a name in the default registry.
    pub(crate) fn resolve(self, py: Python<'_>) -> PyResult<Scale> {
        match self {
            Self::Scale(scale) => Ok(scale.0.clone()),
            Self::Name(name) => get_default_registry(py)?
                .borrow(py)
                .0
                .parse_scale(&name)
                .map_err(to_py),
        }
    }
}

/// Fills the `inchworm_core.units` submodule.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    for function in [
        wrap_pyfunction!(get_default_registry, m)?,
        wrap_pyfunction!(set_default_registry, m)?,
        wrap_pyfunction!(unpickle_unit, m)?,
        wrap_pyfunction!(unpickle_scale, m)?,
    ] {
        // PyO3 names the defining module, our `units` submodule; report the public package
        // instead, as the classes do with `module = "inchworm_units"`.
        function.setattr("__module__", "inchworm_units")?;
        m.add_function(function)?;
    }
    m.add_class::<PyUnit>()?;
    m.add_class::<PyScale>()?;
    m.add_class::<PyConverter>()?;
    m.add_class::<PySystem>()?;
    m.add_class::<PyUnitRegistry>()?;
    m.add("UnitError", m.py().get_type::<PyUnitError>())?;
    Ok(())
}
