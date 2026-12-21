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
use crate::quantities::{PyQuantity, convert::convert, policy_or_effective, to_py};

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

/// Where the function `name` takes its quantities and how it treats their units, if quantities
/// support it.
fn entry(name: &str) -> Option<(Operands, UnitRule)> {
    FUNCTIONS
        .iter()
        .find(|(func, ..)| *func == name)
        .map(|&(_, operands, rule)| (operands, rule))
}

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

/// Whether `value` is a quantity, or a list or tuple holding one.
fn holds_quantity(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    if value.is_instance_of::<PyQuantity>() {
        return Ok(true);
    }
    if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
        for item in value.try_iter()? {
            if item?.is_instance_of::<PyQuantity>() {
                return Ok(true);
            }
        }
    }
    Ok(false)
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
    let numpy = py.import("numpy")?;
    let ndarray = numpy.getattr("ndarray")?;
    let quantity = py.get_type::<PyQuantity>();
    for kind in types.try_iter()? {
        let kind = kind?;
        let kind = kind.cast::<PyType>()?;
        if !kind.is_subclass(&quantity)? && !kind.is_subclass(&ndarray)? {
            return Ok(py.NotImplemented());
        }
    }
    let name: String = func.getattr("__name__")?.extract()?;
    if !numpy.getattr(name.as_str()).is_ok_and(|own| own.is(func)) {
        return Ok(py.NotImplemented());
    }
    let Some((operands, rule)) = entry(&name) else {
        return Ok(py.NotImplemented());
    };
    for key in ["out", "initial", "prepend", "append"] {
        if kwargs.contains(key)? {
            return Err(PyTypeError::new_err(format!(
                "{key}= is not supported on quantities"
            )));
        }
    }
    let mut args: Vec<Bound<'py, PyAny>> = args.iter().collect();
    // The values holding the operands: the arguments, or the sequence in the first one.
    let mut values: Vec<Bound<'py, PyAny>> = match operands {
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
    if positions.is_empty() {
        return Err(PyTypeError::new_err(format!(
            "{name} takes quantities only as its array arguments, given by position"
        )));
    }
    let mut units = Vec::with_capacity(positions.len());
    let mut magnitudes = Vec::with_capacity(positions.len());
    for &i in &positions {
        let value = &values[i];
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
    for ((&i, magnitude), conversion) in positions.iter().zip(magnitudes).zip(plan.conversions()) {
        values[i] = match conversion {
            Some(converter) => convert(magnitude, *converter)?,
            None => magnitude,
        };
    }
    match operands {
        Operands::Sequence => args[0] = PyList::new(py, values)?.into_any(),
        Operands::First | Operands::At(_) => args = values,
    }
    // A quantity anywhere else would bring NumPy back here, endlessly.
    for value in args.iter().cloned().chain(kwargs.values()) {
        if holds_quantity(&value)? {
            return Err(PyTypeError::new_err(format!(
                "{name} takes quantities only as its array arguments, given by position"
            )));
        }
    }
    let result = func.call(PyTuple::new(py, args)?, Some(kwargs))?;
    let unit = match (rule, &plan.outputs()[0]) {
        (UnitRule::Number, _) | (_, None) => None,
        (UnitRule::SquaredSpread, Some(unit)) => {
            Some(unit.try_pow(Exp::int(2)).map_err(crate::units::to_py)?)
        }
        (_, Some(unit)) => Some(unit.clone()),
    };
    wrap(result, unit.as_ref())
}
