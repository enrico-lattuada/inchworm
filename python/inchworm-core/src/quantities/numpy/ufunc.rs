//! NumPy's ufuncs on quantities and on values on scales: each ufunc's [`Signature`] for
//! quantities and its [`ScaleRule`] for values, `Quantity.__array_ufunc__` and
//! `ScaleValue.__array_ufunc__`.

use inchworm_dimensions::Exp;
use inchworm_quantities::{Readings, Requirement, ResultUnit, Signature};
use inchworm_units::{DeltaUnit, Unit};
use pyo3::{
    exceptions::PyTypeError,
    prelude::*,
    types::{PyDict, PyTuple},
};

use super::{is_plain, wrap};

use crate::quantities::{
    PyQuantity,
    convert::convert,
    exponent::{Exponent, not_exact},
    policy_or_effective,
    scale_value::{PyScaleValue, no_equality},
    to_py,
};

/// How a ufunc treats the units of its arguments and results.
#[derive(Clone, Copy)]
enum UnitRule {
    /// `x * y`: the units multiply.
    Product,
    /// `x / y`: the units divide.
    Quotient,
    /// `x^(num/den)`, no reading: `sqrt`, `square`, `absolute`.
    Power(i64, i64),
    /// `+x`: the unit as it is, readings too.
    Positive,
    /// `x ** p`: an exact scalar `p` on any base, any `p` on a bare dimensionless base.
    Exponentiation,
    /// `x + y`, with the rules of readings.
    Sum,
    /// `x - y`, with the rules of readings.
    Difference,
    /// Two of a kind, `y` in `x`'s unit, the result in it; readings allowed: `maximum`.
    Extremum,
    /// Two of a kind, `y` in `x`'s unit, the result in it; no reading: `hypot`, `fmod`.
    SameKind,
    /// Two of a kind, `y` in `x`'s unit, a number; readings allowed: `less`, `equal`.
    Comparison,
    /// Two of a kind, `y` in `x`'s unit, a number; no reading.
    FloorDivide,
    /// `floor_divide` and `remainder` at once: a number and `x`'s unit.
    DivMod,
    /// Any unit, readings too, a number: `isnan`.
    Predicate,
    /// Any unit, no reading, a number: `sign` (the sign of a reading depends on its unit).
    Sign,
    /// `x`'s unit, with `y`'s sign.
    CopySign,
    /// `x * 2^n`, `n` a number: `x`'s unit.
    LdExp,
    /// A step on `x`, with the number `h0` at zero: a number.
    Heaviside,
    /// A dimensionless argument of any kind, converted to the coherent unit of its kind (`90°` to
    /// `π/2`): a number.
    Trigonometric,
    /// A bare dimensionless argument: a number (radians).
    InverseTrigonometric,
    /// Two of a kind: a number (radians).
    Arctan2,
    /// Bare dimensionless arguments, normalised to factor 1, and numbers: `exp`, `floor`.
    Dimensionless { arguments: usize, results: usize },
    /// No unit can make sense of it: bitwise and logical ufuncs, and conversions of angles,
    /// which are `to("rad")`.
    Rejected,
}

/// How a ufunc treats values on a scale. The zero of a scale is a choice, so a ufunc takes values
/// only where its answer is the same whichever related scale they are read on.
#[derive(Clone, Copy)]
enum ScaleRule {
    /// `+x`: the value as it is.
    Identity,
    /// `x + y`: a value moved up by a quantity, in either order; a value.
    Shift,
    /// `x - y`: a value moved down by a quantity, a value; or the quantity between two values.
    Difference,
    /// Two values of a family, `y` read on `x`'s scale, and one of the two: `maximum`.
    Selection,
    /// Two values of a family, both read on their root scale, a number: `less`.
    Comparison,
    /// Refused between two values, as `==` is: `equal`.
    Equality,
    /// Any value, a number: `isnan`.
    Predicate,
    /// Its answer would depend on where the zero of the scale is: `multiply`, `sign`.
    Rejected,
}

/// Every ufunc of NumPy 2.4, by name, with how it treats units and how it treats values on
/// scales.
const UFUNCS: &[(&str, UnitRule, ScaleRule)] = {
    use UnitRule::*;
    const UNARY: UnitRule = Dimensionless {
        arguments: 1,
        results: 1,
    };
    const NO: ScaleRule = ScaleRule::Rejected;
    const BINARY: UnitRule = Dimensionless {
        arguments: 2,
        results: 1,
    };
    const SPLIT: UnitRule = Dimensionless {
        arguments: 1,
        results: 2,
    };
    &[
        ("multiply", Product, NO),
        ("matmul", Product, NO),
        ("vecdot", Product, NO),
        ("matvec", Product, NO),
        ("vecmat", Product, NO),
        ("divide", Quotient, NO),
        ("sqrt", Power(1, 2), NO),
        ("cbrt", Power(1, 3), NO),
        ("square", Power(2, 1), NO),
        ("reciprocal", Power(-1, 1), NO),
        ("absolute", Power(1, 1), NO),
        ("fabs", Power(1, 1), NO),
        ("negative", Power(1, 1), NO),
        ("conjugate", Power(1, 1), NO),
        ("positive", Positive, ScaleRule::Identity),
        ("power", Exponentiation, NO),
        ("float_power", Exponentiation, NO),
        ("add", Sum, ScaleRule::Shift),
        ("subtract", Difference, ScaleRule::Difference),
        ("maximum", Extremum, ScaleRule::Selection),
        ("minimum", Extremum, ScaleRule::Selection),
        ("fmax", Extremum, ScaleRule::Selection),
        ("fmin", Extremum, ScaleRule::Selection),
        ("remainder", SameKind, NO),
        ("fmod", SameKind, NO),
        ("hypot", SameKind, NO),
        ("greater", Comparison, ScaleRule::Comparison),
        ("greater_equal", Comparison, ScaleRule::Comparison),
        ("less", Comparison, ScaleRule::Comparison),
        ("less_equal", Comparison, ScaleRule::Comparison),
        ("equal", Comparison, ScaleRule::Equality),
        ("not_equal", Comparison, ScaleRule::Equality),
        ("floor_divide", FloorDivide, NO),
        ("divmod", DivMod, NO),
        ("isfinite", Predicate, ScaleRule::Predicate),
        ("isinf", Predicate, ScaleRule::Predicate),
        ("isnan", Predicate, ScaleRule::Predicate),
        ("signbit", Sign, NO),
        ("sign", Sign, NO),
        ("copysign", CopySign, NO),
        ("ldexp", LdExp, NO),
        ("heaviside", Heaviside, NO),
        ("sin", Trigonometric, NO),
        ("cos", Trigonometric, NO),
        ("tan", Trigonometric, NO),
        ("arcsin", InverseTrigonometric, NO),
        ("arccos", InverseTrigonometric, NO),
        ("arctan", InverseTrigonometric, NO),
        ("arctan2", Arctan2, NO),
        ("exp", UNARY, NO),
        ("exp2", UNARY, NO),
        ("expm1", UNARY, NO),
        ("log", UNARY, NO),
        ("log2", UNARY, NO),
        ("log10", UNARY, NO),
        ("log1p", UNARY, NO),
        ("sinh", UNARY, NO),
        ("cosh", UNARY, NO),
        ("tanh", UNARY, NO),
        ("arcsinh", UNARY, NO),
        ("arccosh", UNARY, NO),
        ("arctanh", UNARY, NO),
        ("floor", UNARY, NO),
        ("ceil", UNARY, NO),
        ("trunc", UNARY, NO),
        ("rint", UNARY, NO),
        ("spacing", UNARY, NO),
        ("logaddexp", BINARY, NO),
        ("logaddexp2", BINARY, NO),
        ("nextafter", BINARY, NO),
        ("frexp", SPLIT, NO),
        ("modf", SPLIT, NO),
        ("deg2rad", Rejected, NO),
        ("rad2deg", Rejected, NO),
        ("radians", Rejected, NO),
        ("degrees", Rejected, NO),
        ("bitwise_and", Rejected, NO),
        ("bitwise_or", Rejected, NO),
        ("bitwise_xor", Rejected, NO),
        ("bitwise_count", Rejected, NO),
        ("invert", Rejected, NO),
        ("left_shift", Rejected, NO),
        ("right_shift", Rejected, NO),
        ("gcd", Rejected, NO),
        ("lcm", Rejected, NO),
        ("logical_and", Rejected, NO),
        ("logical_or", Rejected, NO),
        ("logical_xor", Rejected, NO),
        ("logical_not", Rejected, NO),
        ("isnat", Rejected, NO),
    ]
};

/// The name of `ufunc` and its two rules, if it is NumPy's own and in the table.
fn rules_of(ufunc: &Bound<'_, PyAny>) -> PyResult<Option<(String, UnitRule, ScaleRule)>> {
    let py = ufunc.py();
    let name: String = ufunc.getattr("__name__")?.extract()?;
    let numpy = py.import("numpy")?;
    if !numpy.getattr(name.as_str()).is_ok_and(|own| own.is(ufunc)) {
        return Ok(None);
    }
    Ok(UFUNCS
        .iter()
        .find(|(func, ..)| *func == name)
        .map(|&(_, rule, scale_rule)| (name, rule, scale_rule)))
}

/// Each of NumPy's ufuncs by name, with whether quantities support it, then whether values on
/// scales do.
pub(in crate::quantities) fn support() -> Vec<(&'static str, bool, bool)> {
    UFUNCS
        .iter()
        .map(|(name, rule, scale_rule)| {
            (
                *name,
                !matches!(rule, UnitRule::Rejected),
                !matches!(scale_rule, ScaleRule::Rejected | ScaleRule::Equality),
            )
        })
        .collect()
}

/// A `TypeError` if `kwargs` has one of `keys`, which `owner` ("quantities") do not support.
fn refuse_keywords(kwargs: Option<&Bound<'_, PyDict>>, keys: &[&str], owner: &str) -> PyResult<()> {
    let Some(kwargs) = kwargs else {
        return Ok(());
    };
    for key in keys {
        if kwargs.contains(key)? {
            return Err(PyTypeError::new_err(format!(
                "{key}= is not supported on {owner}"
            )));
        }
    }
    Ok(())
}

/// What a ufunc of two arguments of a kind gives.
#[derive(Clone, Copy)]
enum SameKindResult {
    /// The first argument's unit: `maximum`.
    UnitOfFirst,
    /// A number: `less`.
    Number,
}

/// Two arguments of a kind, the second converted to the first's unit.
fn same_kind(readings: Readings, result: SameKindResult) -> Signature {
    Signature::new(|s| {
        let x = s.argument(Requirement::Any, readings);
        s.argument(Requirement::SameKindAs(x), readings);
        s.result(match result {
            SameKindResult::UnitOfFirst => ResultUnit::UnitOf(x),
            SameKindResult::Number => ResultUnit::Number,
        });
    })
}

/// `arguments` bare dimensionless arguments, converted to `one`, and `results` numbers.
fn dimensionless(arguments: usize, results: usize, one: &Unit) -> Signature {
    Signature::new(|s| {
        for _ in 0..arguments {
            s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
        }
        for _ in 0..results {
            s.result(ResultUnit::Number);
        }
    })
}

/// The signature of a ufunc following `rule`; `None` if no unit makes sense of it. `exponent` is the
/// exact exponent of [`UnitRule::Exponentiation`], if it has one.
fn signature(rule: UnitRule, exponent: Option<Exp>) -> Option<Signature> {
    let one = Unit::Delta(DeltaUnit::dimensionless());
    Some(match rule {
        UnitRule::Rejected => return None,
        UnitRule::Product => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            let y = s.argument(Requirement::Any, Readings::Rejected);
            s.result(ResultUnit::Product(vec![(x, Exp::ONE), (y, Exp::ONE)]));
        }),
        UnitRule::Quotient => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            let y = s.argument(Requirement::Any, Readings::Rejected);
            s.result(ResultUnit::Product(vec![(x, Exp::ONE), (y, -Exp::ONE)]));
        }),
        UnitRule::Power(num, den) => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            let exp = Exp::new(num, den).expect("the table's constants are valid exponents");
            s.result(ResultUnit::Product(vec![(x, exp)]));
        }),
        UnitRule::Positive => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Allowed);
            s.result(ResultUnit::UnitOf(x));
        }),
        UnitRule::Exponentiation => Signature::new(|s| {
            // Without an exact exponent, `x` converts to `1`, which stays `1` to any power.
            let (requirement, power) = match exponent {
                Some(power) => (Requirement::Any, power),
                None => (Requirement::ConvertedTo(one.clone()), Exp::ONE),
            };
            let x = s.argument(requirement, Readings::Rejected);
            s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
            s.result(ResultUnit::Product(vec![(x, power)]));
        }),
        UnitRule::Sum => Signature::sum(),
        UnitRule::Difference => Signature::difference(),
        UnitRule::Extremum => same_kind(Readings::Allowed, SameKindResult::UnitOfFirst),
        UnitRule::SameKind => same_kind(Readings::Rejected, SameKindResult::UnitOfFirst),
        UnitRule::Comparison => same_kind(Readings::Allowed, SameKindResult::Number),
        UnitRule::FloorDivide => same_kind(Readings::Rejected, SameKindResult::Number),
        UnitRule::DivMod => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            s.argument(Requirement::SameKindAs(x), Readings::Rejected);
            s.result(ResultUnit::Number);
            s.result(ResultUnit::UnitOf(x));
        }),
        UnitRule::Predicate => Signature::new(|s| {
            s.argument(Requirement::Any, Readings::Allowed);
            s.result(ResultUnit::Number);
        }),
        UnitRule::Sign => Signature::new(|s| {
            s.argument(Requirement::Any, Readings::Rejected);
            s.result(ResultUnit::Number);
        }),
        UnitRule::CopySign => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            s.argument(Requirement::Any, Readings::Rejected);
            s.result(ResultUnit::UnitOf(x));
        }),
        UnitRule::LdExp => Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
            s.result(ResultUnit::UnitOf(x));
        }),
        UnitRule::Heaviside => Signature::new(|s| {
            s.argument(Requirement::Any, Readings::Rejected);
            s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
            s.result(ResultUnit::Number);
        }),
        UnitRule::Trigonometric => Signature::new(|s| {
            s.argument(Requirement::AnyDimensionless, Readings::Rejected);
            s.result(ResultUnit::Number);
        }),
        UnitRule::InverseTrigonometric => Signature::new(|s| {
            s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
            s.result(ResultUnit::Number);
        }),
        UnitRule::Arctan2 => Signature::new(|s| {
            let y = s.argument(Requirement::Any, Readings::Rejected);
            s.argument(Requirement::SameKindAs(y), Readings::Rejected);
            s.result(ResultUnit::Number);
        }),
        UnitRule::Dimensionless { arguments, results } => dimensionless(arguments, results, &one),
    })
}

/// `Quantity.__array_ufunc__`: `ufunc`'s `method` on `inputs`, at least one of them a quantity.
/// Each input is converted by the plan of the ufunc's signature, the ufunc runs on the
/// magnitudes, and each result is wrapped in its unit. `NotImplemented` for a ufunc, a method or
/// an input it does not handle, so that NumPy tries the other inputs, then raises `TypeError`.
///
/// Methods: `__call__`; `reduce` of `add`, `maximum` and `minimum`, and `accumulate` of `add`,
/// whose results keep the input's unit.
pub(in crate::quantities) fn array_ufunc<'py>(
    ufunc: &Bound<'py, PyAny>,
    method: &str,
    inputs: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Py<PyAny>> {
    let py = ufunc.py();
    let numpy = py.import("numpy")?;
    let Some((name, rule, _)) = rules_of(ufunc)? else {
        return Ok(py.NotImplemented());
    };
    let reduction = match method {
        "__call__" => false,
        "reduce" if matches!(name.as_str(), "add" | "maximum" | "minimum") => true,
        "accumulate" if name == "add" => true,
        _ => return Ok(py.NotImplemented()),
    };
    refuse_keywords(kwargs, &["out", "where", "initial"], "quantities")?;
    let mut units = Vec::new();
    let mut magnitudes = Vec::new();
    for input in inputs.iter() {
        if let Ok(quantity) = input.cast::<PyQuantity>() {
            let quantity = quantity.get();
            units.push(Some(quantity.unit_ref().clone()));
            magnitudes.push(quantity.magnitude_py(py));
        } else if is_plain(&input, &numpy)? {
            units.push(None);
            magnitudes.push(input);
        } else {
            return Ok(py.NotImplemented());
        }
    }
    let policy = policy_or_effective(py, None)?;
    let mut exact = None;
    if matches!(rule, UnitRule::Exponentiation)
        && let [_, magnitude] = magnitudes.as_mut_slice()
    {
        let exponent = Exponent::new(magnitude.clone(), units[1].take().as_ref(), &policy)?;
        *magnitude = exponent.value;
        exact = exponent.exact;
    }
    let Some(signature) = signature(rule, exact) else {
        return Ok(py.NotImplemented());
    };
    let planned_units: Vec<Option<&Unit>> = if reduction {
        vec![units[0].as_ref(); 2]
    } else {
        units.iter().map(Option::as_ref).collect()
    };
    let plan = match signature.plan(&planned_units, &policy) {
        Ok(plan) => plan,
        // An exponent that is not exact gets the signature of a bare dimensionless base: say why.
        Err(err) if matches!(rule, UnitRule::Exponentiation) && exact.is_none() => {
            return Err(not_exact(err));
        }
        Err(err) => return Err(to_py(err)),
    };
    let converted = magnitudes
        .into_iter()
        .zip(plan.conversions())
        .map(|(magnitude, converter)| match converter {
            Some(converter) => convert(magnitude, *converter),
            None => Ok(magnitude),
        })
        .collect::<PyResult<Vec<_>>>()?;
    let function = if reduction {
        ufunc.getattr(method)?
    } else {
        ufunc.clone()
    };
    let results = function.call(PyTuple::new(py, converted)?, kwargs)?;
    let outputs = plan.outputs();
    if outputs.len() == 1 {
        return wrap(results, outputs[0].as_ref());
    }
    let wrapped = results
        .try_iter()?
        .zip(outputs)
        .map(|(result, unit)| wrap(result?, unit.as_ref()))
        .collect::<PyResult<Vec<_>>>()?;
    Ok(PyTuple::new(py, wrapped)?.into_any().unbind())
}

/// An input of a ufunc that takes values on scales.
#[derive(FromPyObject)]
enum Operand<'py> {
    Value(PyRef<'py, PyScaleValue>),
    Quantity(PyRef<'py, PyQuantity>),
}

/// `ScaleValue.__array_ufunc__`: `ufunc`'s `method` on `inputs`, at least one of them a value on
/// a scale. The ufunc's [`ScaleRule`] says which inputs it takes and what the result is: a value,
/// a quantity or a number. `add` and `subtract` are the operators `+` and `-`, and `positive`
/// is the operator `+value`. `NotImplemented` for a ufunc, a method or an input the rule does
/// not take (a plain number, two values to add), so that NumPy raises `TypeError`, as the
/// operators do.
///
/// Methods: `__call__`; `reduce` of `maximum`, `minimum`, `fmax` and `fmin`, whose result stays
/// on the input's scale.
pub(in crate::quantities) fn scale_ufunc<'py>(
    ufunc: &Bound<'py, PyAny>,
    method: &str,
    inputs: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Py<PyAny>> {
    use Operand::{Quantity, Value};
    let py = ufunc.py();
    let Some((name, _, rule)) = rules_of(ufunc)? else {
        return Ok(py.NotImplemented());
    };
    let function = match (method, rule) {
        ("__call__", _) => ufunc.clone(),
        ("reduce", ScaleRule::Selection) => ufunc.getattr(method)?,
        _ => return Ok(py.NotImplemented()),
    };
    refuse_keywords(kwargs, &["out", "where", "initial"], "values on scales")?;
    let numpy = py.import("numpy")?;
    let mut operands = Vec::with_capacity(inputs.len());
    for input in inputs.iter() {
        let Ok(operand) = input.extract::<Operand<'_>>() else {
            // An array of quantities has an error of its own; any other input is left to its
            // own type.
            is_plain(&input, &numpy)?;
            return Ok(py.NotImplemented());
        };
        operands.push(operand);
    }
    let on = |value: &PyScaleValue, result: Bound<'py, PyAny>| -> PyResult<Py<PyAny>> {
        Ok(Py::new(py, PyScaleValue::wrap(&result, value.scale_ref().clone())?)?.into_any())
    };
    match (rule, operands.as_slice()) {
        (
            ScaleRule::Shift,
            [Value(value), Quantity(quantity)] | [Quantity(quantity), Value(value)],
        ) => {
            no_keywords(&name, kwargs)?;
            Ok(Py::new(py, value.plus(py, quantity)?)?.into_any())
        }
        (ScaleRule::Difference, [Value(value), Quantity(quantity)]) => {
            no_keywords(&name, kwargs)?;
            Ok(Py::new(py, value.minus(py, quantity)?)?.into_any())
        }
        (ScaleRule::Difference, [Value(value), Value(other)]) => {
            no_keywords(&name, kwargs)?;
            Ok(Py::new(py, value.difference(py, other)?)?.into_any())
        }
        // One input is `+x` or a reduction; two are a call.
        (ScaleRule::Identity | ScaleRule::Selection, [Value(value)]) => {
            on(value, function.call((value.magnitude_py(py),), kwargs)?)
        }
        (ScaleRule::Selection, [Value(value), Value(other)]) => {
            let other = other.read_on(py, value.scale_ref())?;
            let magnitudes = (value.magnitude_py(py), other.magnitude_py(py));
            on(value, function.call(magnitudes, kwargs)?)
        }
        (ScaleRule::Comparison, [Value(value), Value(other)]) => Ok(function
            .call(value.on_root_scale(py, other)?, kwargs)?
            .unbind()),
        (ScaleRule::Equality, [Value(_), Value(_)]) => Err(no_equality(&format!("np.{name}"))),
        (ScaleRule::Predicate, [Value(value)]) => {
            Ok(function.call((value.magnitude_py(py),), kwargs)?.unbind())
        }
        _ => Ok(py.NotImplemented()),
    }
}

/// A `TypeError` if `kwargs` has a keyword: `name` on values on scales is an operator, which
/// takes none.
fn no_keywords(name: &str, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
    match kwargs.and_then(|kwargs| kwargs.keys().iter().next()) {
        Some(key) => Err(PyTypeError::new_err(format!(
            "{key}= is not supported by {name} on values on scales"
        ))),
        None => Ok(()),
    }
}
