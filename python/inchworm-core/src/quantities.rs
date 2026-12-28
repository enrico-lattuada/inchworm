//! Bindings for `inchworm-quantities`: `Quantity`, `QuantityError`, the global compatibility
//! policy, and the scope variable behind `allow`.

mod convert;
mod exponent;
mod lazy;
mod numpy;
mod scale_value;

use std::cmp::Ordering;

use inchworm_quantities::{CompatPolicy, Quantity, QuantityError, global_policy};
use inchworm_units::{DeltaUnit, Unit, UnitError};
use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
    pyclass::CompareOp,
    sync::PyOnceLock,
    types::{
        IntoPyDict, PyBool, PyBytes, PyDict, PyFloat, PyInt, PyIterator, PyList, PyString, PyTuple,
        PyType,
    },
};

use crate::{
    dimensions::PyCompatPolicy,
    units::{PySystem, PyUnit, PyUnitRegistry, UnitLike, get_default_registry},
};

use convert::convert;
use exponent::{Exponent, not_exact};
use lazy::Lazy;
use scale_value::PyScaleValue;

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

/// The number of array axes of `magnitude` (NumPy's `ndim`): 0 for a number, such as a float or a
/// `Fraction`, which has no `ndim`.
fn axes(magnitude: &Bound<'_, PyAny>) -> PyResult<usize> {
    match magnitude.getattr_opt("ndim")? {
        Some(ndim) => ndim.extract(),
        None => Ok(0),
    }
}

/// The shape of `magnitude` (NumPy's `shape`): `()` for a number, which has no `shape`.
fn shape<'py>(magnitude: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    match magnitude.getattr_opt("shape")? {
        Some(shape) => Ok(shape),
        None => Ok(PyTuple::empty(magnitude.py()).into_any()),
    }
}

/// The number of elements of `magnitude` (NumPy's `size`): 1 for a number, which has no `size`.
fn size(magnitude: &Bound<'_, PyAny>) -> PyResult<usize> {
    match magnitude.getattr_opt("size")? {
        Some(size) => size.extract(),
        None => Ok(1),
    }
}

/// `magnitude`, if it has an axis to take elements from; else a `TypeError` saying that `owner`
/// (`"a quantity"`) with a scalar magnitude `what` (`"has no len()"`).
fn elements<'py>(
    magnitude: Bound<'py, PyAny>,
    owner: &str,
    what: &str,
) -> PyResult<Bound<'py, PyAny>> {
    if axes(&magnitude)? == 0 {
        return Err(PyTypeError::new_err(format!(
            "{owner} with a scalar magnitude {what}"
        )));
    }
    Ok(magnitude)
}

/// The order of `a` and `b` by Python's `<`, `==` and `>`: `None` if none of them holds, as for
/// NaN.
fn order(a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyResult<Option<Ordering>> {
    Ok(if a.lt(b)? {
        Some(Ordering::Less)
    } else if a.eq(b)? {
        Some(Ordering::Equal)
    } else if a.gt(b)? {
        Some(Ordering::Greater)
    } else {
        None
    })
}

/// Returns whether `value` is an array of objects with a quantity among them. Such an array is not
/// a magnitude: each of its elements has a unit of its own.
fn holds_quantities(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Some(dtype) = value.getattr_opt("dtype")? else {
        return Ok(false);
    };
    let of_objects = match dtype.getattr_opt("kind")? {
        Some(kind) => kind.eq("O")?,
        None => false,
    };
    if !of_objects {
        return Ok(false);
    }
    let Some(elements) = value.getattr_opt("flat")? else {
        return Ok(false);
    };
    for element in elements.try_iter()? {
        if element?.is_instance_of::<PyQuantity>() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The error of an array of quantities given where a magnitude or an array of numbers is taken.
fn array_of_quantities() -> PyErr {
    PyTypeError::new_err(
        "an array of quantities is not a magnitude, since each element has its own unit; \
        np.stack([...]) makes one quantity of them",
    )
}

/// A quantity by its magnitude: a float, computed in Rust, or any other Python value (an array,
/// a `Fraction`), computed with its own operators.
enum Inner {
    Float(Quantity<f64>),
    Object(Quantity<Py<PyAny>>),
}

/// A magnitude in a unit.
#[pyclass(name = "Quantity", module = "inchworm_quantities", frozen)]
pub struct PyQuantity(Inner);

/// The elements of a quantity along its first axis, each a quantity in its unit: what
/// `iter(q)` gives.
#[pyclass(name = "QuantityIterator", module = "inchworm_quantities", frozen)]
struct QuantityIterator {
    elements: Py<PyIterator>,
    unit: Unit,
}

#[pymethods]
impl QuantityIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<PyQuantity>> {
        let Some(element) = self.elements.bind(py).clone().next() else {
            return Ok(None);
        };
        Ok(Some(PyQuantity::with(
            Value::new(&element?)?,
            self.unit.clone(),
        )))
    }
}

/// A magnitude as Python gives it: a float for `int` and `float` instances, the value itself
/// otherwise.
enum Value {
    Float(f64),
    Object(Py<PyAny>),
}

impl Value {
    /// The magnitude `value` gives, by its type.
    ///
    /// # Errors
    ///
    /// Returns `TypeError` for a value that cannot be a magnitude: `str`, `bytes`, `None`, a
    /// `list`/`tuple`, a `dict`, a quantity, or an array of quantities, whose unit would be lost
    /// inside another.
    fn new(value: &Bound<'_, PyAny>) -> PyResult<Self> {
        if value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>() {
            return Ok(Self::Float(value.extract()?));
        }
        if value.is_instance_of::<PyQuantity>() {
            return Err(PyTypeError::new_err(
                "a magnitude cannot be a quantity; use q.to(unit) to change its unit, or \
                q.magnitude for its value",
            ));
        }
        if value.is_instance_of::<PyScaleValue>() {
            return Err(PyTypeError::new_err(
                "a magnitude cannot be a value on a scale; use value.to(scale) to read it on \
                another scale, value.since_scale_zero() for the quantity from the zero of its \
                scale, or value.magnitude for its number",
            ));
        }
        if holds_quantities(value)? {
            return Err(array_of_quantities());
        }
        if value.is_none()
            || value.is_instance_of::<PyString>()
            || value.is_instance_of::<PyBytes>()
            || value.is_instance_of::<PyList>()
            || value.is_instance_of::<PyTuple>()
            || value.is_instance_of::<PyDict>()
        {
            return Err(PyTypeError::new_err(format!(
                "a magnitude must be a number or an array, not {}; for a list, pass numpy.asarray(...)",
                value.get_type().name()?
            )));
        }
        Ok(Self::Object(value.clone().unbind()))
    }
}

/// The right operand of `*` and `/`: a quantity, a unit, or a dimensionless magnitude.
#[derive(FromPyObject)]
enum Operand<'py> {
    Quantity(PyRef<'py, PyQuantity>),
    Unit(PyRef<'py, PyUnit>),
    Value(MagnitudeOperand<'py>),
}

/// The exponent of `**`: a dimensionless quantity, or a dimensionless magnitude.
#[derive(FromPyObject)]
enum ExponentOperand<'py> {
    Quantity(PyRef<'py, PyQuantity>),
    Value(MagnitudeOperand<'py>),
}

/// numbers.Number, fetched on first use.
static NUMBER: PyOnceLock<Py<PyAny>> = PyOnceLock::new();

/// Returns whether an operator takes `value` as a magnitude: a number (any `numbers.Number`) or
/// an array (any object with `__array_namespace__`, the marker of the Python array API standard).
fn is_magnitude(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    if value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>() {
        return Ok(true);
    }
    if value.hasattr("__array_namespace__")? {
        return Ok(true);
    }
    let py = value.py();
    let number = NUMBER.get_or_try_init(py, || {
        Ok::<_, PyErr>(py.import("numbers")?.getattr("Number")?.unbind())
    })?;
    value.is_instance(number.bind(py))
}

/// An operand that an operator takes as a magnitude: a number or an array. For any other operand
/// the operator returns `NotImplemented`, as PyO3 does when it cannot extract an argument, and
/// Python then asks that operand: a container of quantities, such as a pandas Series, applies the
/// operation to each of its elements.
struct MagnitudeOperand<'py>(Bound<'py, PyAny>);

impl<'py> FromPyObject<'_, 'py> for MagnitudeOperand<'py> {
    type Error = PyErr;

    fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if is_magnitude(&value)? {
            return Ok(Self(value.to_owned()));
        }
        Err(left_to_the_operand())
    }
}

/// The error for an operand that is not for this operator to handle. PyO3 turns it into
/// `NotImplemented`, so its message is never shown.
fn left_to_the_operand() -> PyErr {
    PyTypeError::new_err("the operand handles this operation")
}

/// The other side of `==` and `!=`: a quantity, or a number, or an array, which no quantity
/// equals. Any other operand is left to its own type, as for [`MagnitudeOperand`].
enum Comparand<'py> {
    Quantity(Bound<'py, PyQuantity>),
    Magnitude,
}

impl<'py> FromPyObject<'_, 'py> for Comparand<'py> {
    type Error = PyErr;

    fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(quantity) = value.cast::<PyQuantity>() {
            return Ok(Self::Quantity(quantity.to_owned()));
        }
        if is_magnitude(&value)? {
            return Ok(Self::Magnitude);
        }
        Err(left_to_the_operand())
    }
}

impl PyQuantity {
    /// `float` on two float quantities; else `lazy`, done by Python.
    fn binary(
        &self,
        rhs: &Self,
        py: Python<'_>,
        float: impl FnOnce(&Quantity<f64>, &Quantity<f64>) -> Result<Quantity<f64>, QuantityError>,
        lazy: impl FnOnce(&Quantity<Lazy>, &Quantity<Lazy>) -> Result<Quantity<Lazy>, QuantityError>,
    ) -> PyResult<Self> {
        if let (Inner::Float(a), Inner::Float(b)) = (&self.0, &rhs.0) {
            return float(a, b).map(|q| Self(Inner::Float(q))).map_err(to_py);
        }
        let result = lazy(&self.lazy(Lazy::Left), &rhs.lazy(Lazy::Right)).map_err(to_py)?;
        Self::evaluate(&result, &self.magnitude_py(py), Some(&rhs.magnitude_py(py)))
    }

    /// A quantity of `magnitude` in `unit`.
    fn with(magnitude: Value, unit: Unit) -> Self {
        match magnitude {
            Value::Float(n) => Self(Inner::Float(Quantity::new(n, unit))),
            Value::Object(obj) => Self(Inner::Object(Quantity::new(obj, unit))),
        }
    }

    /// The unit, whatever the magnitude.
    fn unit_ref(&self) -> &Unit {
        match &self.0 {
            Inner::Float(q) => q.unit(),
            Inner::Object(q) => q.unit(),
        }
    }

    /// The magnitude as a Python value.
    fn magnitude_py<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        match &self.0 {
            Inner::Float(q) => PyFloat::new(py, *q.magnitude()).into_any(),
            Inner::Object(q) => q.magnitude().bind(py).clone(),
        }
    }

    /// This quantity with the magnitude `slot`, for a Rust operation to record arithmetic on.
    fn lazy(&self, slot: Lazy) -> Quantity<Lazy> {
        Quantity::new(slot, self.unit_ref().clone())
    }

    /// The quantity `result` describes, its arithmetic done on `left` and `right`.
    fn evaluate(
        result: &Quantity<Lazy>,
        left: &Bound<'_, PyAny>,
        right: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let magnitude = result.magnitude().eval(left, right)?;
        Ok(Self::with(Value::new(&magnitude)?, result.unit().clone()))
    }

    /// `float` on a float quantity; else `lazy`, done by Python.
    fn unary(
        &self,
        py: Python<'_>,
        float: impl FnOnce(&Quantity<f64>) -> Result<Quantity<f64>, QuantityError>,
        lazy: impl FnOnce(&Quantity<Lazy>) -> Result<Quantity<Lazy>, QuantityError>,
    ) -> PyResult<Self> {
        if let Inner::Float(a) = &self.0 {
            return float(a).map(|q| Self(Inner::Float(q))).map_err(to_py);
        }
        let result = lazy(&self.lazy(Lazy::Left)).map_err(to_py)?;
        Self::evaluate(&result, &self.magnitude_py(py), None)
    }

    /// A dimensionless quantity of `value`: the operand of `q * value` and `value / q`.
    fn dimensionless(value: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self::with(
            Value::new(value)?,
            Unit::Delta(DeltaUnit::dimensionless()),
        ))
    }

    /// The magnitude, if it has an axis to take elements from; else a `TypeError` saying the
    /// quantity `what` (`"has no len()"`).
    fn elements<'py>(&self, py: Python<'py>, what: &str) -> PyResult<Bound<'py, PyAny>> {
        elements(self.magnitude_py(py), "a quantity", what)
    }

    /// The physical order of `self` and `other`, of which at least one has a magnitude other
    /// than float: compared in base units by Python's `<` and `==`. A `TypeError` for arrays.
    fn object_cmp(&self, py: Python<'_>, other: &Self) -> PyResult<Option<Ordering>> {
        let (left, right) = (self.magnitude_py(py), other.magnitude_py(py));
        for magnitude in [&left, &right] {
            if axes(magnitude)? > 0 {
                return Err(PyTypeError::new_err(
                    "arrays have no single physical order; compare them elementwise with \
                    np.less, np.equal, or np.greater",
                ));
            }
        }
        let Some((a, b)) = self
            .lazy(Lazy::Left)
            .in_common_base_units(&other.lazy(Lazy::Right))
        else {
            return Ok(None);
        };
        let a = a.eval(&left, Some(&right))?;
        let b = b.eval(&left, Some(&right))?;
        order(&a, &b)
    }

    /// `self == other` or `self != other` (`op`), structurally: the magnitudes compared by `op`
    /// in the same units; in different units, every element unequal, in the shape of that
    /// comparison.
    fn structural(
        &self,
        py: Python<'_>,
        other: Comparand<'_>,
        op: CompareOp,
    ) -> PyResult<Py<PyAny>> {
        let unequal = matches!(op, CompareOp::Ne);
        let Comparand::Quantity(other) = other else {
            return Ok(PyBool::new(py, unequal).to_owned().into_any().unbind());
        };
        let other = other.get();
        if let (Inner::Float(a), Inner::Float(b)) = (&self.0, &other.0) {
            return Ok(PyBool::new(py, (a == b) != unequal)
                .to_owned()
                .into_any()
                .unbind());
        }
        if self.unit_ref() != other.unit_ref() {
            return Ok(self.filled(other, py, unequal)?.unbind());
        }
        let compared = self
            .magnitude_py(py)
            .rich_compare(other.magnitude_py(py), op)?;
        Ok(compared.unbind())
    }

    /// `value` for each element of the magnitudes of `self` and `other` broadcast together: an
    /// array of it for arrays, `value` itself for scalars. The answer of an elementwise
    /// comparison that does not depend on the magnitudes.
    fn filled<'py>(
        &self,
        other: &Self,
        py: Python<'py>,
        value: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let compared = self
            .magnitude_py(py)
            .rich_compare(other.magnitude_py(py), CompareOp::Eq)?;
        // `x & False` is `False` and `False ^ value` is `value`, elementwise for arrays.
        compared.bitand(false)?.bitxor(value)
    }
}

#[pymethods]
impl PyQuantity {
    #[new]
    fn new(py: Python<'_>, magnitude: &Bound<'_, PyAny>, unit: UnitLike<'_>) -> PyResult<Self> {
        Ok(Self::with(Value::new(magnitude)?, unit.resolve(py)?))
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
            .map(|q| Self(Inner::Float(q)))
            .map_err(to_py)
    }

    /// The magnitude, in `unit`: a float, or the value the quantity was made with (not a copy).
    #[getter]
    fn magnitude<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        self.magnitude_py(py)
    }

    /// The unit the magnitude is expressed in.
    #[getter]
    fn unit(&self) -> PyUnit {
        PyUnit(self.unit_ref().clone())
    }

    /// The shape of the magnitude: `()` for a number.
    #[getter]
    fn shape<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        shape(&self.magnitude_py(py))
    }

    /// The number of axes of the magnitude: 0 for a number.
    #[getter]
    fn ndim(&self, py: Python<'_>) -> PyResult<usize> {
        axes(&self.magnitude_py(py))
    }

    /// The number of elements of the magnitude: 1 for a number.
    #[getter]
    fn size(&self, py: Python<'_>) -> PyResult<usize> {
        size(&self.magnitude_py(py))
    }

    /// The length of the magnitude's first axis.
    fn __len__(&self, py: Python<'_>) -> PyResult<usize> {
        self.elements(py, "has no len()")?.len()
    }

    /// The elements `key` selects (an index, a slice, a mask), in this quantity's unit.
    fn __getitem__(&self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<Self> {
        let selected = self.elements(py, "cannot be indexed")?.get_item(key)?;
        Ok(Self::with(Value::new(&selected)?, self.unit_ref().clone()))
    }

    /// The elements along the first axis, each a quantity in this unit, one at a time.
    fn __iter__(&self, py: Python<'_>) -> PyResult<QuantityIterator> {
        Ok(QuantityIterator {
            elements: self.elements(py, "is not iterable")?.try_iter()?.unbind(),
            unit: self.unit_ref().clone(),
        })
    }

    /// The truth of the magnitude, as for a number: `0 m` is false, in every unit. A reading has
    /// none, since it would depend on the unit: `0 °C` is `32 °F`.
    fn __bool__(&self, py: Python<'_>) -> PyResult<bool> {
        if matches!(self.unit_ref(), Unit::Point(_)) {
            return Err(PyQuantityError::new_err(format!(
                "a reading (`{}`) has no truth value, since it would depend on the unit; \
                 compare it instead",
                self.unit_ref()
            )));
        }
        self.magnitude_py(py).is_truthy()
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
        self.unary(
            py,
            |q| q.to_with(&unit, &policy),
            |q| q.to_with(&unit, &policy),
        )
    }

    /// `self + rhs`, with `policy`, if given, replacing the global policy and the active scopes.
    #[pyo3(signature = (rhs, *, policy = None))]
    fn add(&self, py: Python<'_>, rhs: &Self, policy: Option<&PyCompatPolicy>) -> PyResult<Self> {
        let policy = policy_or_effective(py, policy)?;
        self.binary(
            rhs,
            py,
            |a, b| a.try_add_with(b, &policy),
            |a, b| a.try_add_with(b, &policy),
        )
    }

    fn __add__(&self, py: Python<'_>, rhs: &Self) -> PyResult<Self> {
        self.add(py, rhs, None)
    }

    /// `self - rhs`, with `policy`, if given, replacing the global policy and the active scopes.
    #[pyo3(signature = (rhs, *, policy = None))]
    fn sub(&self, py: Python<'_>, rhs: &Self, policy: Option<&PyCompatPolicy>) -> PyResult<Self> {
        let policy = policy_or_effective(py, policy)?;
        self.binary(
            rhs,
            py,
            |a, b| a.try_sub_with(b, &policy),
            |a, b| a.try_sub_with(b, &policy),
        )
    }

    fn __sub__(&self, py: Python<'_>, rhs: &Self) -> PyResult<Self> {
        self.sub(py, rhs, None)
    }

    fn __mul__(&self, py: Python<'_>, rhs: Operand<'_>) -> PyResult<Self> {
        match rhs {
            Operand::Quantity(q) => self.binary(&q, py, |a, b| a.try_mul(b), |a, b| a.try_mul(b)),
            Operand::Unit(unit) => self.unary(
                py,
                |q| times_unit(q, &unit.0, Unit::try_mul),
                |q| times_unit(q, &unit.0, Unit::try_mul),
            ),
            Operand::Value(MagnitudeOperand(value)) => match Value::new(&value)? {
                Value::Float(n) => self.unary(py, |q| q.try_mul_scalar(n), |q| q.try_mul_scalar(n)),
                Value::Object(_) => {
                    let rhs = Self::dimensionless(&value)?;
                    self.binary(&rhs, py, |a, b| a.try_mul(b), |a, b| a.try_mul(b))
                }
            },
        }
    }

    fn __truediv__(&self, py: Python<'_>, rhs: Operand<'_>) -> PyResult<Self> {
        match rhs {
            Operand::Quantity(q) => self.binary(&q, py, |a, b| a.try_div(b), |a, b| a.try_div(b)),
            Operand::Unit(unit) => self.unary(
                py,
                |q| times_unit(q, &unit.0, Unit::try_div),
                |q| times_unit(q, &unit.0, Unit::try_div),
            ),
            Operand::Value(MagnitudeOperand(value)) => match Value::new(&value)? {
                Value::Float(n) => self.unary(py, |q| q.try_div_scalar(n), |q| q.try_div_scalar(n)),
                Value::Object(_) => {
                    let rhs = Self::dimensionless(&value)?;
                    self.binary(&rhs, py, |a, b| a.try_div(b), |a, b| a.try_div(b))
                }
            },
        }
    }

    fn __rmul__(&self, py: Python<'_>, lhs: MagnitudeOperand<'_>) -> PyResult<Self> {
        match Value::new(&lhs.0)? {
            Value::Float(n) => self.unary(py, |q| q.try_mul_scalar(n), |q| q.try_mul_scalar(n)),
            Value::Object(_) => Self::dimensionless(&lhs.0)?.binary(
                self,
                py,
                |a, b| a.try_mul(b),
                |a, b| a.try_mul(b),
            ),
        }
    }

    fn __rtruediv__(&self, py: Python<'_>, lhs: MagnitudeOperand<'_>) -> PyResult<Self> {
        match Value::new(&lhs.0)? {
            Value::Float(n) => self.unary(py, |q| q.try_scalar_div(n), |q| q.try_scalar_div(n)),
            Value::Object(_) => Self::dimensionless(&lhs.0)?.binary(
                self,
                py,
                |a, b| a.try_div(b),
                |a, b| a.try_div(b),
            ),
        }
    }

    fn __neg__(&self, py: Python<'_>) -> PyResult<Self> {
        self.unary(py, |q| q.try_neg(), |q| q.try_neg())
    }

    /// The same quantity, its magnitude copied if it is an array.
    fn __pos__(&self, py: Python<'_>) -> PyResult<Self> {
        let magnitude = self.magnitude_py(py).pos()?;
        Ok(Self::with(Value::new(&magnitude)?, self.unit_ref().clone()))
    }

    /// The absolute value, in the same unit. No reading: its sign depends on the unit.
    fn __abs__(&self, py: Python<'_>) -> PyResult<Self> {
        if let Unit::Point(point) = self.unit_ref() {
            return Err(to_py(QuantityError::ReadingArgument {
                unit: point.to_string(),
            }));
        }
        let magnitude = self.magnitude_py(py).abs()?;
        Ok(Self::with(Value::new(&magnitude)?, self.unit_ref().clone()))
    }

    /// The magnitude and the unit to the power `exponent`. A quantity with a dimension takes an
    /// exact one, an int or a `Fraction`; a dimensionless quantity also takes any other number, and
    /// an array.
    fn __pow__(
        &self,
        py: Python<'_>,
        exponent: ExponentOperand<'_>,
        modulo: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        reject_modulus(modulo)?;
        let policy = policy_or_effective(py, None)?;
        let exponent = match exponent {
            ExponentOperand::Quantity(q) => {
                Exponent::new(q.magnitude_py(py), Some(q.unit_ref()), &policy)?
            }
            ExponentOperand::Value(MagnitudeOperand(value)) => Exponent::new(value, None, &policy)?,
        };
        let (base, unit) = match exponent.exact {
            Some(exact) => {
                let unit = self.unit_ref().try_pow(exact);
                (self.magnitude_py(py), unit.map_err(crate::units::to_py)?)
            }
            None => {
                let one = Unit::Delta(DeltaUnit::dimensionless());
                let converter = self.unit_ref().converter_to_with(&one, &policy);
                let converter = converter.map_err(not_exact)?;
                (convert(self.magnitude_py(py), converter)?, one)
            }
        };
        Ok(Self::with(Value::new(&exponent.raise(&base)?)?, unit))
    }

    /// The number, or the array, `base` to the power of this dimensionless quantity.
    fn __rpow__(
        &self,
        py: Python<'_>,
        base: MagnitudeOperand<'_>,
        modulo: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        reject_modulus(modulo)?;
        let policy = policy_or_effective(py, None)?;
        let exponent = Exponent::new(self.magnitude_py(py), Some(self.unit_ref()), &policy)?;
        Self::dimensionless(&exponent.raise(&base.0)?)
    }

    /// Structural equality: the same magnitude in the same unit (`1 km != 1000 m`; see
    /// `is_close`). Elementwise for arrays: equal elements in the same unit, none in different
    /// units. `False` for any other type.
    fn __eq__(&self, py: Python<'_>, other: Comparand<'_>) -> PyResult<Py<PyAny>> {
        self.structural(py, other, CompareOp::Eq)
    }

    /// The negation of `==`, elementwise for arrays.
    fn __ne__(&self, py: Python<'_>, other: Comparand<'_>) -> PyResult<Py<PyAny>> {
        self.structural(py, other, CompareOp::Ne)
    }

    /// Whether `self` and `other` are physically equal within the tolerances, compared in base
    /// units: `|a - b| <= max(rel_tol * max(|a|, |b|), abs_tol)`, elementwise for arrays. `False`,
    /// for each element, for quantities that do not compare.
    #[pyo3(signature = (other, *, rel_tol = 1e-9, abs_tol = 0.0))]
    fn is_close<'py>(
        &self,
        py: Python<'py>,
        other: &Self,
        rel_tol: f64,
        abs_tol: f64,
    ) -> PyResult<Py<PyAny>> {
        if let (Inner::Float(a), Inner::Float(b)) = (&self.0, &other.0) {
            return Ok(PyBool::new(py, a.is_close(b, rel_tol, abs_tol))
                .to_owned()
                .into_any()
                .unbind());
        }
        let Some((a, b)) = self
            .lazy(Lazy::Left)
            .in_common_base_units(&other.lazy(Lazy::Right))
        else {
            return Ok(self.filled(other, py, false)?.unbind());
        };
        let (left, right) = (self.magnitude_py(py), other.magnitude_py(py));
        let a = a.eval(&left, Some(&right))?;
        let b = b.eval(&left, Some(&right))?;
        // `d <= max(x, y, z)` is `d <= x or d <= y or d <= z`: written with `|`, it holds
        // elementwise for arrays, with no `max` of arrays.
        let difference = a.sub(&b)?.abs()?;
        let within = |bound| difference.rich_compare(bound, CompareOp::Le);
        let close = within(abs_tol.into_pyobject(py)?.into_any())?
            .bitor(within(a.abs()?.mul(rel_tol)?)?)?
            .bitor(within(b.abs()?.mul(rel_tol)?)?)?;
        Ok(close.unbind())
    }

    /// -1, 0, or 1 as `self` is physically less than, equal to, or greater than `other`; `None`
    /// when they do not compare (incompatible dimensions, a reading and a difference, NaN).
    /// Arrays have no single order: compare them elementwise with `np.less`, `np.equal`, or
    /// `np.greater`.
    fn physical_cmp(&self, py: Python<'_>, other: &Self) -> PyResult<Option<i8>> {
        let ordering = match (&self.0, &other.0) {
            (Inner::Float(a), Inner::Float(b)) => a.physical_cmp(b),
            _ => self.object_cmp(py, other)?,
        };
        Ok(ordering.map(|ordering| ordering as i8))
    }

    /// This quantity in `system`'s units. A reading is returned unchanged.
    fn to_system(&self, py: Python<'_>, system: &PySystem) -> PyResult<Self> {
        self.unary(py, |q| q.to_system(&system.0), |q| q.to_system(&system.0))
    }

    /// This quantity in `system`'s preferred unit for its dimension, or unchanged if there is
    /// none. A reading is returned unchanged.
    fn to_preferred(&self, py: Python<'_>, system: &PySystem) -> PyResult<Self> {
        self.unary(
            py,
            |q| q.to_preferred(&system.0),
            |q| q.to_preferred(&system.0),
        )
    }

    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        match &self.0 {
            Inner::Float(q) => Ok(q.to_string()),
            Inner::Object(q) => {
                let magnitude = q.magnitude().bind(py).str()?.to_string();
                Ok(Quantity::new(magnitude, q.unit().clone()).to_string())
            }
        }
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        match &self.0 {
            Inner::Float(q) => Ok(format!("Quantity('{q}')")),
            Inner::Object(q) => Ok(format!(
                "Quantity({}, '{}')",
                q.magnitude().bind(py).repr()?,
                q.unit()
            )),
        }
    }

    /// `format(q, spec)`: the magnitude formatted with `spec`, then the unit. A `#` in `spec`
    /// shows the unit in its pretty form. Without a `spec`, as `str(q)`.
    fn __format__(&self, py: Python<'_>, spec: &str) -> PyResult<String> {
        if spec.is_empty() {
            return self.__str__(py);
        }
        let magnitude = py
            .import("builtins")?
            .call_method1("format", (self.magnitude_py(py), spec))?
            .extract::<String>()?;
        let unit = match self.unit_ref() {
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

    /// Pickles the quantity as `Quantity(magnitude, unit)`; see `Unit` for what its unit needs.
    fn __reduce__<'py>(
        &self,
        py: Python<'py>,
    ) -> (Bound<'py, PyType>, (Bound<'py, PyAny>, PyUnit)) {
        (py.get_type::<Self>(), (self.magnitude_py(py), self.unit()))
    }

    /// For a float magnitude, `self`: such a quantity is immutable. Otherwise a quantity with a
    /// copy of the magnitude.
    fn __copy__(slf: Bound<'_, Self>) -> PyResult<Bound<'_, Self>> {
        let py = slf.py();
        let copied = match &slf.get().0 {
            Inner::Float(_) => return Ok(slf),
            Inner::Object(q) => py.import("copy")?.call_method1("copy", (q.magnitude(),))?,
        };
        let unit = slf.get().unit_ref().clone();
        Bound::new(
            py,
            Self(Inner::Object(Quantity::new(copied.unbind(), unit))),
        )
    }

    /// For a float magnitude, `self`: such a quantity is immutable. Otherwise a quantity with a
    /// deep copy of the magnitude.
    fn __deepcopy__<'py>(
        slf: Bound<'py, Self>,
        memo: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, Self>> {
        let py = slf.py();
        let copied = match &slf.get().0 {
            Inner::Float(_) => return Ok(slf),
            Inner::Object(q) => py
                .import("copy")?
                .call_method1("deepcopy", (q.magnitude(), memo))?,
        };
        let unit = slf.get().unit_ref().clone();
        Bound::new(
            py,
            Self(Inner::Object(Quantity::new(copied.unbind(), unit))),
        )
    }

    /// What NumPy makes of the quantity in `np.asarray(q)` and `np.array([q, q])`: one element of
    /// an array of objects, as pandas needs for a single quantity. A quantity holding an array is
    /// refused, since it would be boxed as one object instead of giving its values, and so is any
    /// other `dtype`, which would drop the unit: `magnitude` gives the values, and `np.stack`
    /// builds one quantity from several.
    #[pyo3(signature = (dtype = None, copy = None))]
    fn __array__<'py>(
        slf: &Bound<'py, Self>,
        dtype: Option<&Bound<'py, PyAny>>,
        copy: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let _ = copy;
        let py = slf.py();
        if axes(&slf.get().magnitude_py(py))? > 0 {
            return Err(PyTypeError::new_err(
                "a quantity holding an array does not convert to a plain array: NumPy would box \
                 it as one object, not its values; use q.magnitude for the values, or \
                 np.stack([...]) to build a quantity from several",
            ));
        }
        let numpy = py.import("numpy")?;
        if let Some(dtype) = dtype {
            let dtype = numpy.call_method1("dtype", (dtype,))?;
            if dtype.ne(numpy.getattr("object_")?)? {
                return Err(PyTypeError::new_err(format!(
                    "a quantity does not convert to {dtype}, which would drop its unit; use \
                    q.magnitude for its value",
                )));
            }
        }
        // A 0-d array of objects holding the quantity itself.
        let boxed = numpy.call_method1("empty", ((), "object"))?;
        boxed.set_item((), slf)?;
        Ok(boxed)
    }

    /// NumPy's ufuncs on quantities (`np.sqrt(q)`, `np.maximum(a, b)`): each converts its
    /// inputs and gives its results the units its signature says.
    #[pyo3(signature = (ufunc, method, *inputs, **kwargs))]
    fn __array_ufunc__<'py>(
        &self,
        ufunc: &Bound<'py, PyAny>,
        method: &str,
        inputs: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Py<PyAny>> {
        numpy::ufunc::array_ufunc(ufunc, method, inputs, kwargs)
    }

    /// NumPy's other functions on quantities (`np.mean(q)`, `np.concatenate([a, b])`): those
    /// with a known treatment of units convert their quantities and give their result its unit;
    /// any other raises `TypeError`.
    fn __array_function__<'py>(
        &self,
        func: &Bound<'py, PyAny>,
        types: &Bound<'py, PyAny>,
        args: &Bound<'py, PyTuple>,
        kwargs: &Bound<'py, PyDict>,
    ) -> PyResult<Py<PyAny>> {
        numpy::function::array_function(func, types, args, kwargs)
    }
}

/// The error of `pow(q, exponent, modulo)`, whose modulus quantities do not support.
fn reject_modulus(modulo: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
    match modulo {
        Some(_) => Err(PyValueError::new_err(
            "pow() with a modulus is not supported",
        )),
        None => Ok(()),
    }
}

/// `q` with its unit combined with `unit` by `combine` (`Unit::try_mul` or `Unit::try_div`), and
/// its magnitude unchanged: `q * unit` and `q / unit`.
fn times_unit<M: Clone>(
    q: &Quantity<M>,
    unit: &Unit,
    combine: fn(&Unit, &Unit) -> Result<Unit, UnitError>,
) -> Result<Quantity<M>, QuantityError> {
    Ok(Quantity::new(
        q.magnitude().clone(),
        combine(q.unit(), unit)?,
    ))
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
    m.add_class::<PyScaleValue>()?;
    m.add("_numpy_ufuncs", numpy::ufunc::support())?;
    m.add("_numpy_functions", numpy::function::supported())?;
    m.add("QuantityError", m.py().get_type::<PyQuantityError>())?;
    Ok(())
}
