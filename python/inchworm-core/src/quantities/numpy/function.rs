//! NumPy's functions on quantities: how each function treats units, and
//! `Quantity.__array_function__`.

use inchworm_dimensions::Exp;
use inchworm_quantities::{Readings, Requirement, ResultUnit, Signature};
use inchworm_units::Unit;
use pyo3::{
    exceptions::PyTypeError,
    prelude::*,
    types::{PyDict, PyList, PyTuple, PyType},
};

use super::{is_plain, wrap};
use crate::quantities::{
    PyQuantity, convert::convert, policy_or_effective, scale_value::PyScaleValue, to_py,
};

/// Where a function takes its quantities.
#[derive(Clone, Copy)]
enum Operands {
    /// The first argument: `np.mean(q)`.
    First,
    /// Each array of the sequence in the first argument: `np.concatenate([a, b])`.
    Sequence,
    /// The arguments at these positions, those given and not `None`: `np.where(condition, x, y)`.
    At(&'static [usize]),
}

/// How a function treats the units of its quantities.
#[derive(Clone, Copy)]
enum UnitRule {
    /// A plain number, whatever the unit: a shape, an index, a count.
    Number,
    /// The unit of the quantity, a reading included: `mean`, `sort`, `reshape`.
    Same,
    /// A sum of the quantity's elements, in its unit; readings do not add up.
    Sum,
    /// Differences of the quantity's elements: a reading's give a difference (`std`, `diff`).
    Spread,
    /// The square of a spread: `var`.
    SquaredSpread,
    /// Quantities of one kind, converted to the first one's unit: `concatenate`, `where`.
    Join,
}

/// NumPy's functions that quantities support, where each takes its quantities and how it treats
/// their units. Any other function is left to NumPy, which raises `TypeError`.
const FUNCTIONS: &[(&str, Operands, UnitRule)] = {
    use Operands::*;
    use UnitRule::*;
    &[
        // Shapes, indices, and counts.
        ("shape", First, Number),
        ("ndim", First, Number),
        ("size", First, Number),
        ("argmax", First, Number),
        ("argmin", First, Number),
        ("nanargmax", First, Number),
        ("nanargmin", First, Number),
        ("argsort", First, Number),
        ("argwhere", First, Number),
        ("nonzero", First, Number),
        ("flatnonzero", First, Number),
        ("count_nonzero", First, Number),
        // The elements rearranged, selected, or averaged, in their unit.
        ("reshape", First, Same),
        ("ravel", First, Same),
        ("transpose", First, Same),
        ("squeeze", First, Same),
        ("expand_dims", First, Same),
        ("moveaxis", First, Same),
        ("swapaxes", First, Same),
        ("broadcast_to", First, Same),
        ("flip", First, Same),
        ("fliplr", First, Same),
        ("flipud", First, Same),
        ("roll", First, Same),
        ("rot90", First, Same),
        ("copy", First, Same),
        ("take", First, Same),
        ("repeat", First, Same),
        ("tile", First, Same),
        ("sort", First, Same),
        ("partition", First, Same),
        ("round", First, Same),
        ("around", First, Same),
        ("max", First, Same),
        ("min", First, Same),
        ("amax", First, Same),
        ("amin", First, Same),
        ("nanmax", First, Same),
        ("nanmin", First, Same),
        ("mean", First, Same),
        ("nanmean", First, Same),
        ("median", First, Same),
        ("nanmedian", First, Same),
        ("percentile", First, Same),
        ("nanpercentile", First, Same),
        ("quantile", First, Same),
        ("nanquantile", First, Same),
        // Sums.
        ("sum", First, Sum),
        ("nansum", First, Sum),
        ("cumsum", First, Sum),
        ("nancumsum", First, Sum),
        ("cumulative_sum", First, Sum),
        // Spreads.
        ("diff", First, Spread),
        ("ptp", First, Spread),
        ("std", First, Spread),
        ("nanstd", First, Spread),
        ("var", First, SquaredSpread),
        ("nanvar", First, SquaredSpread),
        // Joins.
        ("concatenate", Sequence, Join),
        ("stack", Sequence, Join),
        ("hstack", Sequence, Join),
        ("vstack", Sequence, Join),
        ("dstack", Sequence, Join),
        ("column_stack", Sequence, Join),
        ("append", At(&[0, 1]), Join),
        ("where", At(&[1, 2]), Join),
        ("clip", At(&[0, 1, 2]), Join),
    ]
};

/// The names of the functions in the table, for its tests.
pub(in crate::quantities) fn supported() -> Vec<&'static str> {
    FUNCTIONS.iter().map(|(name, ..)| *name).collect()
}

/// The signature of a function following `rule` on quantities in `units`, and the units to plan
/// it for: a sum or a spread is planned as two elements of the quantity.
fn signature<'u>(rule: UnitRule, units: &[Option<&'u Unit>]) -> (Signature, Vec<Option<&'u Unit>>) {
    match rule {
        UnitRule::Join => (
            Signature::new(|s| {
                let first = s.argument(Requirement::Any, Readings::Allowed);
                for _ in 1..units.len() {
                    s.argument(Requirement::SameKindAs(first), Readings::Allowed);
                }
                s.result(ResultUnit::UnitOf(first));
            }),
            units.to_vec(),
        ),
        UnitRule::Number => (
            Signature::new(|s| {
                s.argument(Requirement::Any, Readings::Allowed);
                s.result(ResultUnit::Number);
            }),
            units.to_vec(),
        ),
        UnitRule::Same => (
            Signature::new(|s| {
                let x = s.argument(Requirement::Any, Readings::Allowed);
                s.result(ResultUnit::UnitOf(x));
            }),
            units.to_vec(),
        ),
        UnitRule::Sum => (Signature::sum(), vec![units[0]; 2]),
        UnitRule::Spread | UnitRule::SquaredSpread => (Signature::difference(), vec![units[0]; 2]),
    }
}

/// Which of the two classes a function is called for.
#[derive(Clone, Copy)]
enum Class {
    Quantity,
    #[expect(
        dead_code,
        reason = "for the functions on values on scales, which come next"
    )]
    ScaleValue,
}

impl Class {
    /// What the class is called in a message.
    fn plural(self) -> &'static str {
        match self {
            Self::Quantity => "quantities",
            Self::ScaleValue => "values on scales",
        }
    }

    /// The Python class.
    fn type_object(self, py: Python<'_>) -> Bound<'_, PyType> {
        match self {
            Self::Quantity => py.get_type::<PyQuantity>(),
            Self::ScaleValue => py.get_type::<PyScaleValue>(),
        }
    }

    /// Whether `value` is of the class, or a list or tuple holding one of it.
    fn is_in(self, value: &Bound<'_, PyAny>) -> PyResult<bool> {
        let class = self.type_object(value.py());
        if value.is_instance(&class)? {
            return Ok(true);
        }
        if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
            for item in value.try_iter()? {
                if item?.is_instance(&class)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// A call of a function of the table for one of the two classes: its arguments, and the operands
/// among them.
struct Call<'py> {
    class: Class,
    name: String,
    operands: Operands,
    /// The positional arguments.
    args: Vec<Bound<'py, PyAny>>,
    /// The values holding the operands: the arguments, or the sequence in the first one.
    values: Vec<Bound<'py, PyAny>>,
    /// Where the operands are among `values`: those given and not `None`.
    positions: Vec<usize>,
}

impl<'py> Call<'py> {
    /// The call of NumPy's `func` on `args` and `kwargs` for `class`, with the function's
    /// rule; `None` if it is not for `class` to answer: another type with its own
    /// `__array_function__` among `types`, or a function that is not in the table.
    ///
    /// # Errors
    ///
    /// Returns `TypeError` for a keyword argument the classes do not support, and for a call
    /// with no operand given by position.
    fn new(
        class: Class,
        func: &Bound<'py, PyAny>,
        types: &Bound<'py, PyAny>,
        args: &Bound<'py, PyTuple>,
        kwargs: &Bound<'py, PyDict>,
    ) -> PyResult<Option<(Self, UnitRule)>> {
        let py = func.py();
        let numpy = py.import("numpy")?;
        let ndarray = numpy.getattr("ndarray")?;
        let own = class.type_object(py);
        for kind in types.try_iter()? {
            let kind = kind?;
            let kind = kind.cast::<PyType>()?;
            if !kind.is_subclass(&own)? && !kind.is_subclass(&ndarray)? {
                return Ok(None);
            }
        }
        let name: String = func.getattr("__name__")?.extract()?;
        if !numpy.getattr(name.as_str()).is_ok_and(|own| own.is(func)) {
            return Ok(None);
        }
        let Some(&(_, operands, rule)) = FUNCTIONS.iter().find(|(func, ..)| *func == name) else {
            return Ok(None);
        };
        for key in ["out", "initial", "prepend", "append"] {
            if kwargs.contains(key)? {
                return Err(PyTypeError::new_err(format!(
                    "{key}= is not supported on {}",
                    class.plural()
                )));
            }
        }
        let args: Vec<Bound<'py, PyAny>> = args.iter().collect();
        let values: Vec<Bound<'py, PyAny>> = match operands {
            Operands::Sequence => match args.first() {
                Some(sequence) => sequence.try_iter()?.collect::<PyResult<_>>()?,
                None => Vec::new(),
            },
            Operands::First | Operands::At(_) => args.clone(),
        };
        let positions: Vec<usize> = match operands {
            Operands::First => vec![0],
            Operands::At(positions) => positions.to_vec(),
            Operands::Sequence => (0..values.len()).collect(),
        };
        let positions: Vec<usize> = positions
            .into_iter()
            .filter(|&i| values.get(i).is_some_and(|value| !value.is_none()))
            .collect();
        let call = Self {
            class,
            name,
            operands,
            args,
            values,
            positions,
        };
        if call.positions.is_empty() {
            return Err(call.misplaced());
        }
        Ok(Some((call, rule)))
    }

    /// The operands, in order.
    fn operands(&self) -> impl Iterator<Item = &Bound<'py, PyAny>> {
        self.positions.iter().map(|&i| &self.values[i])
    }

    /// The error of a quantity or a value on a scale given where the function takes none.
    fn misplaced(&self) -> PyErr {
        PyTypeError::new_err(format!(
            "{} takes {} only as its array arguments, given by position",
            self.name,
            self.class.plural()
        ))
    }

    /// The result of `func` with `magnitudes` in place of the operands.
    fn run(
        mut self,
        func: &Bound<'py, PyAny>,
        magnitudes: Vec<Bound<'py, PyAny>>,
        kwargs: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = func.py();
        for (&i, magnitude) in self.positions.iter().zip(magnitudes) {
            self.values[i] = magnitude;
        }
        let args = match self.operands {
            Operands::Sequence => {
                self.args[0] = PyList::new(py, &self.values)?.into_any();
                &self.args
            }
            Operands::First | Operands::At(_) => &self.values,
        };
        // One of the class anywhere else would bring NumPy back here, endlessly.
        for value in args.iter().cloned().chain(kwargs.values()) {
            if self.class.is_in(&value)? {
                return Err(self.misplaced());
            }
        }
        func.call(PyTuple::new(py, args)?, Some(kwargs))
    }
}

/// `Quantity.__array_function__`: NumPy's function `func` on `args` and `kwargs`, of which
/// `types` have `__array_function__`. Each quantity is converted by the plan of the function's
/// signature, the function runs on the magnitudes, and the result is wrapped in its unit.
/// `NotImplemented` for a function quantities do not support, or for another type with its own
/// `__array_function__`, so that NumPy raises `TypeError`.
pub(in crate::quantities) fn array_function<'py>(
    func: &Bound<'py, PyAny>,
    types: &Bound<'py, PyAny>,
    args: &Bound<'py, PyTuple>,
    kwargs: &Bound<'py, PyDict>,
) -> PyResult<Py<PyAny>> {
    let py = func.py();
    let Some((call, rule)) = Call::new(Class::Quantity, func, types, args, kwargs)? else {
        return Ok(py.NotImplemented());
    };
    let numpy = py.import("numpy")?;
    let mut units = Vec::new();
    let mut magnitudes = Vec::new();
    for value in call.operands() {
        if let Ok(quantity) = value.cast::<PyQuantity>() {
            let quantity = quantity.get();
            units.push(Some(quantity.unit_ref().clone()));
            magnitudes.push(quantity.magnitude_py(py));
        } else if is_plain(value, &numpy)? {
            units.push(None);
            magnitudes.push(value.clone());
        } else {
            return Ok(py.NotImplemented());
        }
    }
    let units: Vec<Option<&Unit>> = units.iter().map(Option::as_ref).collect();
    let (signature, planned_units) = signature(rule, &units);
    let plan = signature
        .plan(&planned_units, &policy_or_effective(py, None)?)
        .map_err(to_py)?;
    let converted = magnitudes
        .into_iter()
        .zip(plan.conversions())
        .map(|(magnitude, conversion)| match conversion {
            Some(converter) => convert(magnitude, *converter),
            None => Ok(magnitude),
        })
        .collect::<PyResult<Vec<_>>>()?;
    let result = call.run(func, converted, kwargs)?;
    let unit = match (rule, &plan.outputs()[0]) {
        (UnitRule::Number, _) | (_, None) => None,
        (UnitRule::SquaredSpread, Some(unit)) => {
            Some(unit.try_pow(Exp::int(2)).map_err(crate::units::to_py)?)
        }
        (_, Some(unit)) => Some(unit.clone()),
    };
    wrap(result, unit.as_ref())
}
