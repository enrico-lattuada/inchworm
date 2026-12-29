//! [`PyScaleValue`]: the binding of `ScaleValue`, a magnitude on a scale.

use std::cmp::Ordering;

use inchworm_quantities::{Quantity, QuantityError, ScaleValue};
use inchworm_units::Scale;
use pyo3::{
    basic::CompareOp,
    exceptions::PyTypeError,
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyIterator, PyTuple, PyType},
};

use super::{
    Inner as QuantityInner, PyQuantity, Value, axes, elements, lazy::Lazy, numpy, order, shape,
    size, to_py,
};
use crate::units::{PyScale, PyUnitRegistry, ScaleLike, get_default_registry};

/// A value on a scale by its magnitude: a float, computed in Rust, or any other Python value (an
/// array, a `Fraction`), computed with its own operators.
enum Inner {
    Float(ScaleValue<f64>),
    Object(ScaleValue<Py<PyAny>>),
}

/// A magnitude on a scale: an altitude of 1500 m above sea level, where a `Quantity` is a
/// height of 1500 m. It is counted from the zero of its scale, in the scale's unit.
#[pyclass(name = "ScaleValue", module = "inchworm_quantities", frozen)]
pub struct PyScaleValue(Inner);

/// The right operand of `-`: a quantity, to move the value by, or another value, to take the
/// quantity between the two. Any other operand is left to its own type.
#[derive(FromPyObject)]
enum Subtrahend<'py> {
    Quantity(PyRef<'py, PyQuantity>),
    Value(PyRef<'py, PyScaleValue>),
}

impl PyScaleValue {
    /// The value `magnitude` on `scale`, if it can be a magnitude.
    pub(super) fn wrap(magnitude: &Bound<'_, PyAny>, scale: Scale) -> PyResult<Self> {
        Ok(Self::with(Value::new(magnitude)?, scale))
    }

    /// The value `magnitude` on `scale`.
    fn with(magnitude: Value, scale: Scale) -> Self {
        match magnitude {
            Value::Float(n) => Self(Inner::Float(ScaleValue::new(n, scale))),
            Value::Object(obj) => Self(Inner::Object(ScaleValue::new(obj, scale))),
        }
    }

    /// The scale, whatever the magnitude.
    pub(super) fn scale_ref(&self) -> &Scale {
        match &self.0 {
            Inner::Float(value) => value.scale(),
            Inner::Object(value) => value.scale(),
        }
    }

    /// The magnitude as a Python value.
    pub(super) fn magnitude_py<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        match &self.0 {
            Inner::Float(value) => PyFloat::new(py, *value.magnitude()).into_any(),
            Inner::Object(value) => value.magnitude().bind(py).clone(),
        }
    }

    /// This value with `slot` for a magnitude, for a Rust operation to record arithmetic on.
    fn lazy(&self, slot: Lazy) -> ScaleValue<Lazy> {
        ScaleValue::new(slot, self.scale_ref().clone())
    }

    /// The value `result` describes, its arithmetic done on `left` and `right`.
    fn evaluate(
        result: &ScaleValue<Lazy>,
        left: &Bound<'_, PyAny>,
        right: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let magnitude = result.magnitude().eval(left, right)?;
        Ok(Self::with(Value::new(&magnitude)?, result.scale().clone()))
    }

    /// This value moved by `quantity`: `float` on a float value and a float quantity; else
    /// `lazy`, done by Python.
    fn shifted(
        &self,
        py: Python<'_>,
        quantity: &PyQuantity,
        float: impl FnOnce(&ScaleValue<f64>, &Quantity<f64>) -> Result<ScaleValue<f64>, QuantityError>,
        lazy: impl FnOnce(&ScaleValue<Lazy>, &Quantity<Lazy>) -> Result<ScaleValue<Lazy>, QuantityError>,
    ) -> PyResult<Self> {
        if let (Inner::Float(value), QuantityInner::Float(quantity)) = (&self.0, &quantity.0) {
            return float(value, quantity)
                .map(|value| Self(Inner::Float(value)))
                .map_err(to_py);
        }
        let result = lazy(&self.lazy(Lazy::Left), &quantity.lazy(Lazy::Right)).map_err(to_py)?;
        Self::evaluate(
            &result,
            &self.magnitude_py(py),
            Some(&quantity.magnitude_py(py)),
        )
    }

    /// `value + quantity`: this value moved up by `quantity`.
    pub(super) fn plus(&self, py: Python<'_>, quantity: &PyQuantity) -> PyResult<Self> {
        self.shifted(py, quantity, |v, q| v.try_add(q), |v, q| v.try_add(q))
    }

    /// `value - quantity`: this value moved down by `quantity`.
    pub(super) fn minus(&self, py: Python<'_>, quantity: &PyQuantity) -> PyResult<Self> {
        self.shifted(py, quantity, |v, q| v.try_sub(q), |v, q| v.try_sub(q))
    }

    /// This value read on `target`.
    pub(super) fn read_on(&self, py: Python<'_>, target: &Scale) -> PyResult<Self> {
        match &self.0 {
            Inner::Float(value) => value
                .to(target)
                .map(|value| Self(Inner::Float(value)))
                .map_err(to_py),
            Inner::Object(_) => {
                let result = self.lazy(Lazy::Left).to(target).map_err(to_py)?;
                Self::evaluate(&result, &self.magnitude_py(py), None)
            }
        }
    }

    /// The quantity from `other` to this value, in the unit of this value's scale.
    pub(super) fn difference(&self, py: Python<'_>, other: &Self) -> PyResult<PyQuantity> {
        if let (Inner::Float(a), Inner::Float(b)) = (&self.0, &other.0) {
            return a
                .try_difference(b)
                .map(|quantity| PyQuantity(QuantityInner::Float(quantity)))
                .map_err(to_py);
        }
        let result = self
            .lazy(Lazy::Left)
            .try_difference(&other.lazy(Lazy::Right))
            .map_err(to_py)?;
        PyQuantity::evaluate(
            &result,
            &self.magnitude_py(py),
            Some(&other.magnitude_py(py)),
        )
    }

    /// `a` and `b`, each computed by Python on the magnitudes of `self` and `other`.
    fn both<'py>(
        &self,
        py: Python<'py>,
        other: &Self,
        a: &Lazy,
        b: &Lazy,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let (left, right) = (self.magnitude_py(py), other.magnitude_py(py));
        Ok((a.eval(&left, Some(&right))?, b.eval(&left, Some(&right))?))
    }

    /// The magnitudes of this value and of `other` on the root scale both are placed on,
    /// computed by Python.
    pub(super) fn on_root_scale<'py>(
        &self,
        py: Python<'py>,
        other: &Self,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let (a, b, _) = self
            .lazy(Lazy::Left)
            .on_root_scale(&other.lazy(Lazy::Right))
            .map_err(to_py)?;
        self.both(py, other, &a, &b)
    }

    /// The order of `self` and `other`, of which at least one has a magnitude other than float:
    /// compared on their root scale by Python's `<` and `==`. A `TypeError` for arrays.
    fn object_cmp(&self, py: Python<'_>, other: &Self) -> PyResult<Option<Ordering>> {
        for magnitude in [self.magnitude_py(py), other.magnitude_py(py)] {
            if axes(&magnitude)? > 0 {
                return Err(PyTypeError::new_err(
                    "arrays have no single order; physical_cmp compares one value with another",
                ));
            }
        }
        let Ok((a, b, _)) = self
            .lazy(Lazy::Left)
            .on_root_scale(&other.lazy(Lazy::Right))
        else {
            return Ok(None);
        };
        let (a, b) = self.both(py, other, &a, &b)?;
        order(&a, &b)
    }

    /// The magnitude, if it has an axis to take elements from; else a `TypeError` saying the
    /// value `what` (`"has no len()"`).
    fn elements<'py>(&self, py: Python<'py>, what: &str) -> PyResult<Bound<'py, PyAny>> {
        elements(self.magnitude_py(py), "a value on a scale", what)
    }
}

#[pymethods]
impl PyScaleValue {
    #[new]
    fn new(py: Python<'_>, magnitude: &Bound<'_, PyAny>, scale: ScaleLike<'_>) -> PyResult<Self> {
        if magnitude.is_instance_of::<PyQuantity>() {
            return Err(PyTypeError::new_err(
                "a magnitude cannot be a quantity; use ScaleValue.from_scale_zero(quantity, \
                scale) for the value that lies a quantity above the zero of a scale",
            ));
        }
        Ok(Self::with(Value::new(magnitude)?, scale.resolve(py)?))
    }

    /// The value a text describes: a magnitude, a space, then the name, the symbol or an alias
    /// of a scale (`"1500 alt"`), in `registry`, or else in the default registry.
    #[staticmethod]
    #[pyo3(signature = (text, *, registry = None))]
    fn parse(py: Python<'_>, text: &str, registry: Option<Py<PyUnitRegistry>>) -> PyResult<Self> {
        let registry = match registry {
            Some(registry) => registry,
            None => get_default_registry(py)?,
        };
        ScaleValue::parse(&registry.borrow(py).0, text)
            .map(|value| Self(Inner::Float(value)))
            .map_err(to_py)
    }

    /// The magnitude, counted from the zero of `scale` in the scale's unit: a float, or the
    /// value this one was made with (not a copy).
    #[getter]
    fn magnitude<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        self.magnitude_py(py)
    }

    /// The scale the magnitude is read on.
    #[getter]
    fn scale(&self) -> PyScale {
        PyScale(self.scale_ref().clone())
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

    /// The elements `key` selects (an index, a slice, a mask), on this value's scale.
    fn __getitem__(&self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<Self> {
        let selected = self.elements(py, "cannot be indexed")?.get_item(key)?;
        Ok(Self::with(Value::new(&selected)?, self.scale_ref().clone()))
    }

    /// The elements along the first axis, each a value on this scale, one at a time.
    fn __iter__(&self, py: Python<'_>) -> PyResult<ScaleValueIterator> {
        Ok(ScaleValueIterator {
            elements: self.elements(py, "is not iterable")?.try_iter()?.unbind(),
            scale: self.scale_ref().clone(),
        })
    }

    /// What NumPy makes of the value in `np.asarray(value)` and `np.array([value, value])`: one
    /// element of an array of objects. A value holding an array is refused, since it would be
    /// boxed as one object instead of giving its numbers, and so is any other `dtype`, which
    /// would drop the scale: `magnitude` gives the numbers.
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
                "a value on a scale holding an array does not convert to a plain array: NumPy \
                would box it as one object, not its numbers; use value.magnitude for the numbers",
            ));
        }
        let numpy = py.import("numpy")?;
        if let Some(dtype) = dtype {
            let dtype = numpy.call_method1("dtype", (dtype,))?;
            if dtype.ne(numpy.getattr("object_")?)? {
                return Err(PyTypeError::new_err(format!(
                    "a value on a scale does not convert to {dtype}, which would drop its \
                    scale; use value.magnitude for its number",
                )));
            }
        }
        // A 0-d array of objects holding the value itself.
        let boxed = numpy.call_method1("empty", ((), "object"))?;
        boxed.set_item((), slf)?;
        Ok(boxed)
    }

    /// This value read on `scale`, a scale or the name of one in the default registry. Take a
    /// scale in feet with its zero at `250` on a scale in metres: `1000` on the first is `554.8`
    /// on the second. Fails if the two scales are not related; no compatibility policy takes
    /// part.
    fn to(&self, py: Python<'_>, scale: ScaleLike<'_>) -> PyResult<Self> {
        let target = scale.resolve(py)?;
        self.read_on(py, &target)
    }

    /// The value that lies `quantity` above the zero of `scale`, a scale or the name of one in
    /// the default registry: `304.8 m` from the zero of a scale in feet is `1000` on that scale.
    /// Where the scale's zero is placed plays no part.
    #[staticmethod]
    fn from_scale_zero(
        py: Python<'_>,
        quantity: &PyQuantity,
        scale: ScaleLike<'_>,
    ) -> PyResult<Self> {
        let scale = scale.resolve(py)?;
        match &quantity.0 {
            QuantityInner::Float(quantity) => ScaleValue::from_scale_zero(quantity, &scale)
                .map(|value| Self(Inner::Float(value)))
                .map_err(to_py),
            QuantityInner::Object(_) => {
                let result = ScaleValue::from_scale_zero(&quantity.lazy(Lazy::Left), &scale)
                    .map_err(to_py)?;
                Self::evaluate(&result, &quantity.magnitude_py(py), None)
            }
        }
    }

    /// The quantity that separates this value from the zero of its scale: the same magnitude, in
    /// the scale's unit. `1000` on a scale in feet is `1000 ft` from its zero. Each scale has
    /// its own zero: convert with `to` first to choose which one to measure from.
    fn since_scale_zero(&self, py: Python<'_>) -> PyResult<PyQuantity> {
        match &self.0 {
            Inner::Float(value) => Ok(PyQuantity(QuantityInner::Float(value.since_scale_zero()))),
            Inner::Object(_) => PyQuantity::evaluate(
                &self.lazy(Lazy::Left).since_scale_zero(),
                &self.magnitude_py(py),
                None,
            ),
        }
    }

    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        match &self.0 {
            Inner::Float(value) => Ok(value.to_string()),
            Inner::Object(value) => {
                let magnitude = value.magnitude().bind(py).str()?.to_string();
                Ok(ScaleValue::new(magnitude, value.scale().clone()).to_string())
            }
        }
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        match &self.0 {
            Inner::Float(value) => Ok(format!("ScaleValue('{value}')")),
            Inner::Object(value) => Ok(format!(
                "ScaleValue({}, '{}')",
                value.magnitude().bind(py).repr()?,
                value.scale()
            )),
        }
    }

    /// `format(value, spec)`: the magnitude formatted with `spec`, then the scale's symbol.
    /// Without a `spec`, as `str(value)`.
    fn __format__(&self, py: Python<'_>, spec: &str) -> PyResult<String> {
        if spec.is_empty() {
            return self.__str__(py);
        }
        let magnitude = py
            .import("builtins")?
            .call_method1("format", (self.magnitude_py(py), spec))?
            .extract::<String>()?;
        Ok(format!("{magnitude} {}", self.scale_ref()))
    }

    /// For a float magnitude, `self`: such a value is immutable. Otherwise a value with a copy
    /// of the magnitude.
    fn __copy__(slf: Bound<'_, Self>) -> PyResult<Bound<'_, Self>> {
        let py = slf.py();
        let copied = match &slf.get().0 {
            Inner::Float(_) => return Ok(slf),
            Inner::Object(value) => py
                .import("copy")?
                .call_method1("copy", (value.magnitude(),))?,
        };
        let scale = slf.get().scale_ref().clone();
        Bound::new(
            py,
            Self(Inner::Object(ScaleValue::new(copied.unbind(), scale))),
        )
    }

    /// For a float magnitude, `self`: such a value is immutable. Otherwise a value with a deep
    /// copy of the magnitude.
    fn __deepcopy__<'py>(
        slf: Bound<'py, Self>,
        memo: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, Self>> {
        let py = slf.py();
        let copied = match &slf.get().0 {
            Inner::Float(_) => return Ok(slf),
            Inner::Object(value) => py
                .import("copy")?
                .call_method1("deepcopy", (value.magnitude(), memo))?,
        };
        let scale = slf.get().scale_ref().clone();
        Bound::new(
            py,
            Self(Inner::Object(ScaleValue::new(copied.unbind(), scale))),
        )
    }

    /// NumPy's ufuncs on values on scales (`np.maximum(a, b)`, `np.less(a, b)`): those whose
    /// answer does not depend on where the zero of a scale is; any other raises `TypeError`.
    #[pyo3(signature = (ufunc, method, *inputs, **kwargs))]
    fn __array_ufunc__<'py>(
        &self,
        ufunc: &Bound<'py, PyAny>,
        method: &str,
        inputs: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Py<PyAny>> {
        numpy::ufunc::scale_ufunc(ufunc, method, inputs, kwargs)
    }

    /// NumPy's other functions on values on scales (`np.mean(v)`, `np.concatenate([a, b])`):
    /// those whose answer does not depend on where the zero of a scale is; any other raises
    /// `TypeError`.
    fn __array_function__<'py>(
        &self,
        func: &Bound<'py, PyAny>,
        types: &Bound<'py, PyAny>,
        args: &Bound<'py, PyTuple>,
        kwargs: &Bound<'py, PyDict>,
    ) -> PyResult<Py<PyAny>> {
        numpy::function::scale_function(func, types, args, kwargs)
    }

    /// `value + quantity`: the value moved up by the quantity, converted to the unit of the
    /// scale, on this value's scale. On a scale in feet, `1000` plus `304.8 m` is `2000`. No
    /// compatibility policy takes part. Two values have no sum.
    fn __add__(&self, py: Python<'_>, rhs: &PyQuantity) -> PyResult<Self> {
        self.plus(py, rhs)
    }

    /// `quantity + value`: as `value + quantity`.
    fn __radd__(&self, py: Python<'_>, lhs: &PyQuantity) -> PyResult<Self> {
        self.plus(py, lhs)
    }

    /// `value - quantity`: the value moved down by the quantity, on this value's scale.
    /// `value - other`, of two values: the quantity from `other` to this value, in the unit of
    /// this value's scale, with `other` read on that scale first. No `quantity - value`.
    fn __sub__(&self, py: Python<'_>, rhs: Subtrahend<'_>) -> PyResult<Py<PyAny>> {
        match rhs {
            Subtrahend::Quantity(quantity) => {
                let moved = self.minus(py, &quantity)?;
                Ok(Py::new(py, moved)?.into_any())
            }
            Subtrahend::Value(other) => Ok(Py::new(py, self.difference(py, &other)?)?.into_any()),
        }
    }

    /// The same value on a scale, its magnitude copied if it is an array.
    fn __pos__(&self, py: Python<'_>) -> PyResult<Self> {
        let magnitude = self.magnitude_py(py).pos()?;
        Ok(Self::with(
            Value::new(&magnitude)?,
            self.scale_ref().clone(),
        ))
    }

    /// Raises `TypeError`: two values on scales have no `==`. The same value written on two
    /// scales, or computed in two ways, differs by rounding, so `is_close` takes a tolerance and
    /// `physical_cmp` gives the order. Any other type is left to Python, which answers `False`.
    fn __eq__(&self, _other: &Self) -> PyResult<bool> {
        Err(no_equality("=="))
    }

    /// Raises `TypeError`, as `==` does. Any other type is left to Python, which answers `True`.
    fn __ne__(&self, _other: &Self) -> PyResult<bool> {
        Err(no_equality("!="))
    }

    /// Raises `TypeError`: a value on a scale has no truth value. Zero on one scale is not zero
    /// on another.
    fn __bool__(&self) -> PyResult<bool> {
        Err(PyTypeError::new_err(
            "a value on a scale has no truth value, since zero on one scale is not zero on \
            another; compare it with value.is_close(other, tolerance) or \
            value.physical_cmp(other)",
        ))
    }

    /// Whether `self` and `other` are no further apart than `tolerance`, a quantity:
    /// `|a - b| <= tolerance`, with both values read on the root scale they are placed on and
    /// the tolerance converted to its unit. Elementwise for arrays. There is no relative
    /// tolerance: a fraction of a magnitude depends on where the zero of the scale is. Fails if
    /// the scales are not related, if the tolerance does not convert to their unit, or if it is
    /// negative or not a number.
    fn is_close(
        &self,
        py: Python<'_>,
        other: &Self,
        tolerance: &PyQuantity,
    ) -> PyResult<Py<PyAny>> {
        if let (Inner::Float(a), Inner::Float(b), QuantityInner::Float(tolerance)) =
            (&self.0, &other.0, &tolerance.0)
        {
            let close = a.is_close(b, tolerance).map_err(to_py)?;
            return Ok(PyBool::new(py, close).to_owned().into_any().unbind());
        }
        let (a, b, root) = self
            .lazy(Lazy::Left)
            .on_root_scale(&other.lazy(Lazy::Right))
            .map_err(to_py)?;
        let (a, b) = self.both(py, other, &a, &b)?;
        // The tolerance from the zero of the root scale has for magnitude the tolerance in the
        // root's unit, converted under the rules of the float case.
        let bound = ScaleValue::from_scale_zero(&tolerance.lazy(Lazy::Left), &root)
            .map_err(to_py)?
            .magnitude()
            .eval(&tolerance.magnitude_py(py), None)?;
        // False for a negative element and for NaN.
        let valid = bound.rich_compare(0.0, CompareOp::Ge)?;
        let valid = if axes(&valid)? > 0 {
            valid.call_method0("all")?
        } else {
            valid
        };
        if !valid.is_truthy()? {
            return Err(to_py(QuantityError::InvalidTolerance {
                tolerance: format!("{} {}", bound.str()?, root.unit()),
            }));
        }
        Ok(a.sub(&b)?
            .abs()?
            .rich_compare(bound, CompareOp::Le)?
            .unbind())
    }

    /// -1, 0, or 1 as `self` is less than, equal to, or greater than `other`, compared on the
    /// root scale both are placed on; `None` when they do not compare (unrelated scales, NaN).
    /// Values that differ only by rounding are not equal: see `is_close`. Arrays have no single
    /// order.
    fn physical_cmp(&self, py: Python<'_>, other: &Self) -> PyResult<Option<i8>> {
        let ordering = match (&self.0, &other.0) {
            (Inner::Float(a), Inner::Float(b)) => a.physical_cmp(b),
            _ => self.object_cmp(py, other)?,
        };
        Ok(ordering.map(|ordering| ordering as i8))
    }

    /// Pickles the value as `ScaleValue(magnitude, scale)`; see `Scale` for what its scale needs.
    fn __reduce__<'py>(
        &self,
        py: Python<'py>,
    ) -> (Bound<'py, PyType>, (Bound<'py, PyAny>, PyScale)) {
        (py.get_type::<Self>(), (self.magnitude_py(py), self.scale()))
    }
}

/// The error of `==` and `!=` (`op`) between two values on scales.
pub(super) fn no_equality(op: &str) -> PyErr {
    PyTypeError::new_err(format!(
        "values on scales have no `{op}`, since the answer would depend on rounding; use \
        value.is_close(other, tolerance) for equality within a tolerance, or \
        value.physical_cmp(other) for the order"
    ))
}

/// The elements of a value on a scale along its first axis, each a value on its scale: what
/// `iter(value)` gives.
#[pyclass(name = "ScaleValueIterator", module = "inchworm_quantities", frozen)]
struct ScaleValueIterator {
    elements: Py<PyIterator>,
    scale: Scale,
}

#[pymethods]
impl ScaleValueIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&self, py: Python<'_>) -> PyResult<Option<PyScaleValue>> {
        let Some(element) = self.elements.bind(py).clone().next() else {
            return Ok(None);
        };
        Ok(Some(PyScaleValue::with(
            Value::new(&element?)?,
            self.scale.clone(),
        )))
    }
}
