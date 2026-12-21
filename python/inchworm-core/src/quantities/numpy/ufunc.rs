//! NumPy's ufuncs on quantities: each ufunc's [`Signature`], and `Quantity.__array_ufunc__`.

use inchworm_dimensions::Exp;
use inchworm_quantities::{Readings, Requirement, ResultUnit, Signature};
use inchworm_units::{DeltaUnit, Unit};
use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyFloat, PyInt, PyTuple},
};

use super::{is_plain, radian, wrap};

use crate::quantities::{PyQuantity, convert::convert, policy_or_effective, to_py};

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
    /// A plane angle, converted to rad: a number.
    Trigonometric,
    /// A bare dimensionless argument: an angle in rad.
    InverseTrigonometric,
    /// Two of a kind: an angle in rad.
    Arctan2,
    /// Bare dimensionless arguments, normalised to scale 1, and numbers: `exp`, `floor`.
    Dimensionless { arguments: usize, results: usize },
    /// No unit can make sense of it: bitwise and logical ufuncs, and conversions of angles,
    /// which are `to("rad")`.
    Rejected,
}

/// Every ufunc of NumPy 2.4, by name, with how it treats units.
const UFUNCS: &[(&str, UnitRule)] = {
    use UnitRule::*;
    const UNARY: UnitRule = Dimensionless {
        arguments: 1,
        results: 1,
    };
    const BINARY: UnitRule = Dimensionless {
        arguments: 2,
        results: 1,
    };
    const SPLIT: UnitRule = Dimensionless {
        arguments: 1,
        results: 2,
    };
    &[
        ("multiply", Product),
        ("matmul", Product),
        ("vecdot", Product),
        ("matvec", Product),
        ("vecmat", Product),
        ("divide", Quotient),
        ("sqrt", Power(1, 2)),
        ("cbrt", Power(1, 3)),
        ("square", Power(2, 1)),
        ("reciprocal", Power(-1, 1)),
        ("absolute", Power(1, 1)),
        ("fabs", Power(1, 1)),
        ("negative", Power(1, 1)),
        ("conjugate", Power(1, 1)),
        ("positive", Positive),
        ("power", Exponentiation),
        ("float_power", Exponentiation),
        ("add", Sum),
        ("subtract", Difference),
        ("maximum", Extremum),
        ("minimum", Extremum),
        ("fmax", Extremum),
        ("fmin", Extremum),
        ("remainder", SameKind),
        ("fmod", SameKind),
        ("hypot", SameKind),
        ("greater", Comparison),
        ("greater_equal", Comparison),
        ("less", Comparison),
        ("less_equal", Comparison),
        ("equal", Comparison),
        ("not_equal", Comparison),
        ("floor_divide", FloorDivide),
        ("divmod", DivMod),
        ("isfinite", Predicate),
        ("isinf", Predicate),
        ("isnan", Predicate),
        ("signbit", Sign),
        ("sign", Sign),
        ("copysign", CopySign),
        ("ldexp", LdExp),
        ("heaviside", Heaviside),
        ("sin", Trigonometric),
        ("cos", Trigonometric),
        ("tan", Trigonometric),
        ("arcsin", InverseTrigonometric),
        ("arccos", InverseTrigonometric),
        ("arctan", InverseTrigonometric),
        ("arctan2", Arctan2),
        ("exp", UNARY),
        ("exp2", UNARY),
        ("expm1", UNARY),
        ("log", UNARY),
        ("log2", UNARY),
        ("log10", UNARY),
        ("log1p", UNARY),
        ("sinh", UNARY),
        ("cosh", UNARY),
        ("tanh", UNARY),
        ("arcsinh", UNARY),
        ("arccosh", UNARY),
        ("arctanh", UNARY),
        ("floor", UNARY),
        ("ceil", UNARY),
        ("trunc", UNARY),
        ("rint", UNARY),
        ("spacing", UNARY),
        ("logaddexp", BINARY),
        ("logaddexp2", BINARY),
        ("nextafter", BINARY),
        ("frexp", SPLIT),
        ("modf", SPLIT),
        ("deg2rad", Rejected),
        ("rad2deg", Rejected),
        ("radians", Rejected),
        ("degrees", Rejected),
        ("bitwise_and", Rejected),
        ("bitwise_or", Rejected),
        ("bitwise_xor", Rejected),
        ("bitwise_count", Rejected),
        ("invert", Rejected),
        ("left_shift", Rejected),
        ("right_shift", Rejected),
        ("gcd", Rejected),
        ("lcm", Rejected),
        ("logical_and", Rejected),
        ("logical_or", Rejected),
        ("logical_xor", Rejected),
        ("logical_not", Rejected),
        ("isnat", Rejected),
    ]
};

/// The unit rule of NumPy's ufunc named `name`, if it is in the table.
fn rule_of(name: &str) -> Option<UnitRule> {
    UFUNCS
        .iter()
        .find(|(func, _)| *func == name)
        .map(|&(_, rule)| rule)
}

/// Each of NumPy's ufuncs by name, with whether quantities support it.
pub(in crate::quantities) fn support() -> Vec<(&'static str, bool)> {
    UFUNCS
        .iter()
        .map(|(name, rule)| (*name, !matches!(rule, UnitRule::Rejected)))
        .collect()
}

/// The exact value of `value` as an exponent: an `int`, an integral `float`, or a rational such as
/// a `Fraction`; `None` for anything else, such as an array or `0.5`.
fn exact_exponent(value: &Bound<'_, PyAny>) -> PyResult<Option<Exp>> {
    if value.is_instance_of::<PyInt>() {
        Ok(value.extract::<i64>().ok().map(Exp::int))
    } else if value.is_instance_of::<PyFloat>() {
        let float: f64 = value.extract()?;
        // Whithin -2^53 and +2^53, a float without a fractional part is an exact integer; beyond,
        // the spacing between floats exceeds 1.
        Ok(
            (float.fract() == 0.0 && float.abs() < 9.007_199_254_740_992e15)
                .then(|| Exp::int(float as i64)),
        )
    } else if value.is_instance(&value.py().import("numbers")?.getattr("Rational")?)? {
        let (Ok(num), Ok(den)) = (
            value.getattr("numerator")?.extract::<i64>(),
            value.getattr("denominator")?.extract::<i64>(),
        ) else {
            return Ok(None);
        };
        Ok(Exp::new(num, den).ok())
    } else {
        Ok(None)
    }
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

/// The signature of a ufunc following `rule` on `inputs`, with angles in `rad`; `None` if no unit
/// makes sense of it.
fn signature(
    rule: UnitRule,
    inputs: &[Bound<'_, PyAny>],
    rad: &Unit,
) -> PyResult<Option<Signature>> {
    let one = Unit::Delta(DeltaUnit::dimensionless());
    Ok(Some(match rule {
        UnitRule::Rejected => return Ok(None),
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
        UnitRule::Exponentiation => {
            match inputs.get(1).map(exact_exponent).transpose()?.flatten() {
                Some(power) => Signature::new(|s| {
                    let x = s.argument(Requirement::Any, Readings::Rejected);
                    s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
                    s.result(ResultUnit::Product(vec![(x, power)]));
                }),
                None => dimensionless(2, 1, &one),
            }
        }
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
            s.argument(Requirement::ConvertedTo(rad.clone()), Readings::Rejected);
            s.result(ResultUnit::Number);
        }),
        UnitRule::InverseTrigonometric => Signature::new(|s| {
            s.argument(Requirement::ConvertedTo(one.clone()), Readings::Rejected);
            s.result(ResultUnit::Unit(rad.clone()));
        }),
        UnitRule::Arctan2 => Signature::new(|s| {
            let y = s.argument(Requirement::Any, Readings::Rejected);
            s.argument(Requirement::SameKindAs(y), Readings::Rejected);
            s.result(ResultUnit::Unit(rad.clone()));
        }),
        UnitRule::Dimensionless { arguments, results } => dimensionless(arguments, results, &one),
    }))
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
    let name: String = ufunc.getattr("__name__")?.extract()?;
    let numpy = py.import("numpy")?;
    if !numpy.getattr(name.as_str()).is_ok_and(|own| own.is(ufunc)) {
        return Ok(py.NotImplemented());
    }
    let Some(rule) = rule_of(&name) else {
        return Ok(py.NotImplemented());
    };
    let reduction = match method {
        "__call__" => false,
        "reduce" if matches!(name.as_str(), "add" | "maximum" | "minimum") => true,
        "accumulate" if name == "add" => true,
        _ => return Ok(py.NotImplemented()),
    };
    if let Some(kwargs) = kwargs {
        for key in ["out", "where", "initial"] {
            if kwargs.contains(key)? {
                return Err(PyTypeError::new_err(format!(
                    "{key}= is not supported on quantities"
                )));
            }
        }
    }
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
    let Some(signature) = signature(rule, &magnitudes, &radian(py)?)? else {
        return Ok(py.NotImplemented());
    };
    let planned_units: Vec<Option<&Unit>> = if reduction {
        vec![units[0].as_ref(); 2]
    } else {
        units.iter().map(Option::as_ref).collect()
    };
    let policy = policy_or_effective(py, None)?;
    let plan = match signature.plan(&planned_units, &policy) {
        Ok(plan) => plan,
        // An exponent that is not exact gets the signature of a bare dimensionless base: say why.
        Err(err) if matches!(rule, UnitRule::Exponentiation) => {
            return Err(PyValueError::new_err(format!(
                "{err}; a quantity with a dimension takes an exact scalar exponent, an int or a \
                Fraction (or use np.sqrt, np.cbrt)"
            )));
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
