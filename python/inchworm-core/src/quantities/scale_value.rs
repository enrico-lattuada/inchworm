//! [`PyScaleValue`]: the binding of `ScaleValue`, a magnitude on a scale.

use inchworm_quantities::ScaleValue;
use inchworm_units::Scale;
use pyo3::{exceptions::PyTypeError, prelude::*, types::PyFloat};

use super::{Inner as QuantityInner, PyQuantity, Value, lazy::Lazy, to_py};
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

impl PyScaleValue {
    /// The value `magnitude` on `scale`.
    fn with(magnitude: Value, scale: Scale) -> Self {
        match magnitude {
            Value::Float(n) => Self(Inner::Float(ScaleValue::new(n, scale))),
            Value::Object(obj) => Self(Inner::Object(ScaleValue::new(obj, scale))),
        }
    }

    /// The scale, whatever the magnitude.
    fn scale_ref(&self) -> &Scale {
        match &self.0 {
            Inner::Float(value) => value.scale(),
            Inner::Object(value) => value.scale(),
        }
    }

    /// The magnitude as a Python value.
    fn magnitude_py<'py>(&self, py: Python<'py>) -> Bound<'py, PyAny> {
        match &self.0 {
            Inner::Float(value) => PyFloat::new(py, *value.magnitude()).into_any(),
            Inner::Object(value) => value.magnitude().bind(py).clone(),
        }
    }

    /// This value with a magnitude for a Rust operation to record arithmetic on.
    fn lazy(&self) -> ScaleValue<Lazy> {
        ScaleValue::new(Lazy::Left, self.scale_ref().clone())
    }

    /// The value `result` describes, its arithmetic done on `magnitude`.
    fn evaluate(result: &ScaleValue<Lazy>, magnitude: &Bound<'_, PyAny>) -> PyResult<Self> {
        let magnitude = result.magnitude().eval(magnitude, None)?;
        Ok(Self::with(Value::new(&magnitude)?, result.scale().clone()))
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

    /// This value read on `scale`, a scale or the name of one in the default registry. Take a
    /// scale in feet with its zero at `250` on a scale in metres: `1000` on the first is `554.8`
    /// on the second. Fails if the two scales are not related; no compatibility policy takes
    /// part.
    fn to(&self, py: Python<'_>, scale: ScaleLike<'_>) -> PyResult<Self> {
        let target = scale.resolve(py)?;
        match &self.0 {
            Inner::Float(value) => value
                .to(&target)
                .map(|value| Self(Inner::Float(value)))
                .map_err(to_py),
            Inner::Object(_) => {
                let result = self.lazy().to(&target).map_err(to_py)?;
                Self::evaluate(&result, &self.magnitude_py(py))
            }
        }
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
                Self::evaluate(&result, &quantity.magnitude_py(py))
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
                &self.lazy().since_scale_zero(),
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

    /// `None`: NumPy's ufuncs do not take a value on a scale, and say so with a `TypeError`.
    #[classattr]
    fn __array_ufunc__() -> Option<Py<PyAny>> {
        None
    }
}
