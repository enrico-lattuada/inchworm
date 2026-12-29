//! NumPy's functions on quantities and on values on scales: how each function treats units and
//! how it trests values, `Quantity.__array_function__` and `ScaleValue.__array_function__`.

use inchworm_dimensions::Exp;
use inchworm_quantities::{Readings, Requirement, ResultUnit, Signature};
use inchworm_units::{Scale, Unit};
use pyo3::{
    exceptions::PyTypeError,
    prelude::*,
    types::{PyDict, PyList, PyTuple, PyType},
};

use super::{is_plain, wrap};
use crate::quantities::{
    PyQuantity, convert::convert, policy_or_effective, scale_value::PyScaleValue, to_py,
};

/// Where a function takes its operands: quantities, or values on scales.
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

/// How a function treats values on scales. The zero of a scale is a choice, so a function takes
/// values only where its answer is the same whichever related scale they are read on.
#[derive(Clone, Copy)]
enum ScaleRule {
    /// A plain number, the same on any scale: a shape, the index of the largest element.
    Invariant,
    /// Elements picked or rearranged, on their scale; values of one family are read on the
    /// first one's scale: `sort`, `max`, `concatenate`.
    Selection,
    /// An average of the elements, a value on their scale: `mean`, `median`.
    Mean,
    /// Differences of the elements, a quantity in the unit of their scale: `diff`, `std`.
    Difference,
    /// The square of a difference: `var`.
    SquaredDifference,
    /// Its answer would depend on the scale the values are read on: `sum`, `nonzero`, `round`.
    Rejected,
}

/// NumPy's functions that quantities support, where each takes its quantities and how it treats
/// their units. Any other function is left to NumPy, which raises `TypeError`.
const FUNCTIONS: &[(&str, Operands, UnitRule, ScaleRule)] = {
    use Operands::*;
    use ScaleRule::*;
    use UnitRule::*;
    &[
        // Shapes, indices, and counts.
        ("shape", First, Number, Invariant),
        ("ndim", First, Number, Invariant),
        ("size", First, Number, Invariant),
        ("argmax", First, Number, Invariant),
        ("argmin", First, Number, Invariant),
        ("nanargmax", First, Number, Invariant),
        ("nanargmin", First, Number, Invariant),
        ("argsort", First, Number, Invariant),
        ("argwhere", First, Number, Rejected),
        ("nonzero", First, Number, Rejected),
        ("flatnonzero", First, Number, Rejected),
        ("count_nonzero", First, Number, Rejected),
        // The elements rearranged, selected, or averaged, in their unit.
        ("reshape", First, Same, Selection),
        ("ravel", First, Same, Selection),
        ("transpose", First, Same, Selection),
        ("squeeze", First, Same, Selection),
        ("expand_dims", First, Same, Selection),
        ("moveaxis", First, Same, Selection),
        ("swapaxes", First, Same, Selection),
        ("broadcast_to", First, Same, Selection),
        ("flip", First, Same, Selection),
        ("fliplr", First, Same, Selection),
        ("flipud", First, Same, Selection),
        ("roll", First, Same, Selection),
        ("rot90", First, Same, Selection),
        ("copy", First, Same, Selection),
        ("take", First, Same, Selection),
        ("repeat", First, Same, Selection),
        ("tile", First, Same, Selection),
        ("sort", First, Same, Selection),
        ("partition", First, Same, Selection),
        ("round", First, Same, Rejected),
        ("around", First, Same, Rejected),
        ("max", First, Same, Selection),
        ("min", First, Same, Selection),
        ("amax", First, Same, Selection),
        ("amin", First, Same, Selection),
        ("nanmax", First, Same, Selection),
        ("nanmin", First, Same, Selection),
        ("mean", First, Same, Mean),
        ("nanmean", First, Same, Mean),
        ("median", First, Same, Mean),
        ("nanmedian", First, Same, Mean),
        ("percentile", First, Same, Mean),
        ("nanpercentile", First, Same, Mean),
        ("quantile", First, Same, Mean),
        ("nanquantile", First, Same, Mean),
        // Sums.
        ("sum", First, Sum, Rejected),
        ("nansum", First, Sum, Rejected),
        ("cumsum", First, Sum, Rejected),
        ("nancumsum", First, Sum, Rejected),
        ("cumulative_sum", First, Sum, Rejected),
        // Spreads.
        ("diff", First, Spread, Difference),
        ("ptp", First, Spread, Difference),
        ("std", First, Spread, Difference),
        ("nanstd", First, Spread, Difference),
        ("var", First, SquaredSpread, SquaredDifference),
        ("nanvar", First, SquaredSpread, SquaredDifference),
        // Joins.
        ("concatenate", Sequence, Join, Selection),
        ("stack", Sequence, Join, Selection),
        ("hstack", Sequence, Join, Selection),
        ("vstack", Sequence, Join, Selection),
        ("dstack", Sequence, Join, Selection),
        ("column_stack", Sequence, Join, Selection),
        ("append", At(&[0, 1]), Join, Selection),
        ("where", At(&[1, 2]), Join, Selection),
        ("clip", At(&[0, 1, 2]), Join, Selection),
    ]
};

/// The names of the functions in the table, for its tests.
pub(in crate::quantities) fn supported() -> Vec<(&'static str, bool)> {
    FUNCTIONS
        .iter()
        .map(|(name, .., scales)| (*name, !matches!(scales, ScaleRule::Rejected)))
        .collect()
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
    /// The call of NumPy's `func` on `args` and `kwargs` for `class`, with the function's two
    /// rules; `None` if it is not for `class` to answer: another type with its own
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
    ) -> PyResult<Option<(Self, UnitRule, ScaleRule)>> {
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
        let Some(&(_, operands, units, scales)) = FUNCTIONS.iter().find(|(func, ..)| *func == name)
        else {
            return Ok(None);
        };
        for key in ["out", "initial", "prepend", "append", "mean"] {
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
        Ok(Some((call, units, scales)))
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

    /// Whether the call is `np.diff(x, n=0)`, which gives `x` back.
    fn is_zeroth_difference(&self, kwargs: &Bound<'py, PyDict>) -> PyResult<bool> {
        if self.name != "diff" {
            return Ok(false);
        }
        let n = match self.args.get(1) {
            Some(n) => Some(n.clone()),
            None => kwargs.get_item("n")?,
        };
        match n {
            Some(n) => n.eq(0),
            None => Ok(false),
        }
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
    let Some((call, rule, _)) = Call::new(Class::Quantity, func, types, args, kwargs)? else {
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

/// `ScaleValue.__array_function__`: NumPy's function `func` on `args` and `kwargs`, of which
/// `types` have `__array_function__`. The values are read on the first one's scale, the function
/// runs on the magnitudes, and its [`ScaleRule`] says what the result is: a number, a value on
/// that scale, or a quantity in the scale's unit. `NotImplemented` for a function that is not
/// in the table, or for another type with its own `__array_function__` (a quantity), so that
/// NumPy raises `TypeError`.
///
/// # Errors
///
/// Returns `TypeError` for a function whose answer would depend on the scale, for an operand
/// that is not a value on a scale, and for `np.diff(x, n=0)`, which gives `x` back; fails if the
/// scales are not related.
pub(in crate::quantities) fn scale_function<'py>(
    func: &Bound<'py, PyAny>,
    types: &Bound<'py, PyAny>,
    args: &Bound<'py, PyTuple>,
    kwargs: &Bound<'py, PyDict>,
) -> PyResult<Py<PyAny>> {
    let py = func.py();
    let Some((call, _, rule)) = Call::new(Class::ScaleValue, func, types, args, kwargs)? else {
        return Ok(py.NotImplemented());
    };
    if matches!(rule, ScaleRule::Rejected) {
        return Err(PyTypeError::new_err(format!(
            "{name} takes no value on a scale, since its answer would depend on the scale the \
            values are read on; it takes value.since_scale_zero(), the quantities from the zero \
            of one scale",
            name = call.name
        )));
    }
    if matches!(rule, ScaleRule::Difference) && call.is_zeroth_difference(kwargs)? {
        return Err(PyTypeError::new_err(
            "diff with n=0 gives the values back, which are no differences",
        ));
    }
    if !call
        .operands()
        .any(|operand| operand.is_instance_of::<PyScaleValue>())
    {
        return Err(call.misplaced());
    }
    let numpy = py.import("numpy")?;
    let mut scale: Option<Scale> = None;
    let mut magnitudes = Vec::new();
    for operand in call.operands() {
        let Ok(value) = operand.cast::<PyScaleValue>() else {
            // An array of quantities has an error of its own; any other operand is on no
            // scale.
            is_plain(operand, &numpy)?;
            return Err(PyTypeError::new_err(format!(
                "{} cannot take a value on a scale together with {}, which is on no scale",
                call.name,
                operand.get_type().name()?
            )));
        };
        let value = value.get();
        let scale = scale.get_or_insert_with(|| value.scale_ref().clone());
        magnitudes.push(value.read_on(py, scale)?.magnitude_py(py));
    }
    let scale = scale.expect("a call has an operand");
    let result = call.run(func, magnitudes, kwargs)?;
    let unit = || Unit::Delta(scale.unit().clone());
    match rule {
        ScaleRule::Invariant => Ok(result.unbind()),
        ScaleRule::Selection | ScaleRule::Mean => {
            Ok(Py::new(py, PyScaleValue::wrap(&result, scale)?)?.into_any())
        }
        ScaleRule::Difference => wrap(result, Some(&unit())),
        ScaleRule::SquaredDifference => {
            let squared = unit().try_pow(Exp::int(2)).map_err(crate::units::to_py)?;
            wrap(result, Some(&squared))
        }
        ScaleRule::Rejected => unreachable!("refused above"),
    }
}
