//! [`Signature`]: what a function asks of its arguments' units and what units its results have,
//! and the [`Plan`] that applies it to given units.

use std::{borrow::Cow, marker::PhantomData};

use inchworm_dimensions::{CompatPolicy, Exp};
use inchworm_units::{Converter, DeltaUnit, Unit};

use crate::QuantityError;

/// The plan of a sum or a difference: the conversion of each side, `None` to take it as it is, and
/// the unit of the result.
pub(crate) struct BinaryPlan {
    pub(crate) left: Option<Converter>,
    pub(crate) right: Option<Converter>,
    pub(crate) unit: Unit,
}

/// The conversions of `left` and `right`, and the unit, of `left + right`.
pub(crate) fn sum_plan(
    left: &Unit,
    right: &Unit,
    policy: &CompatPolicy,
) -> Result<BinaryPlan, QuantityError> {
    match (left, right) {
        (Unit::Delta(_), Unit::Delta(_)) => Ok(BinaryPlan {
            left: None,
            right: Some(right.converter_to_with(left, policy)?),
            unit: left.clone(),
        }),
        (Unit::Point(point), Unit::Delta(_)) => {
            let delta = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: None,
                right: Some(right.converter_to_with(&delta, policy)?),
                unit: left.clone(),
            })
        }
        (Unit::Delta(_), Unit::Point(point)) => {
            let delta = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: Some(left.converter_to_with(&delta, policy)?),
                right: None,
                unit: right.clone(),
            })
        }
        (Unit::Point(_), Unit::Point(_)) => Err(QuantityError::ReadingPlusReading {
            left: left.to_string(),
            right: right.to_string(),
        }),
    }
}

/// The conversions of `left` and `right`, and the unit, of `left - right`.
pub(crate) fn difference_plan(
    left: &Unit,
    right: &Unit,
    policy: &CompatPolicy,
) -> Result<BinaryPlan, QuantityError> {
    match (left, right) {
        (Unit::Delta(_), Unit::Delta(_)) => Ok(BinaryPlan {
            left: None,
            right: Some(right.converter_to_with(left, policy)?),
            unit: left.clone(),
        }),
        (Unit::Point(point), Unit::Delta(_)) => {
            let delta = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: None,
                right: Some(right.converter_to_with(&delta, policy)?),
                unit: left.clone(),
            })
        }
        (Unit::Delta(left), Unit::Point(right)) => Err(QuantityError::DifferenceMinusReading {
            left: left.to_string(),
            right: right.to_string(),
        }),
        (Unit::Point(point), Unit::Point(_)) => {
            let unit_out = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: None,
                right: Some(right.converter_to_with(left, policy)?),
                unit: unit_out,
            })
        }
    }
}

/// An argument of the signature being built, from [`SignatureBuilder::argument`]. It can only
/// be used inside the closure given to [`Signature::new`], so it always refers to an argument
/// of that signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argument<'s> {
    index: usize,
    // Invariant in `'s`: each call to `Signature::new` has its own `'s`, so arguments of two
    // signatures never mix.
    brand: PhantomData<fn(&'s ()) -> &'s ()>,
}

/// What a function asks of one argument's unit.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Requirement<'s> {
    /// Any unit, taken as it is: `multiply`, `sqrt`, `isnan`.
    Any,
    /// The kind of that argument, converted to its unit: `maximum`, `hypot`, `less`.
    SameKindAs(Argument<'s>),
    /// A unit convertible to this one, converted to it: `1` for `exp` (`5 %` becomes `0.05`).
    ConvertedTo(Unit),
    /// A dimensionless unit of any kind, converted to the coherent unit of its kind (its base
    /// units, with factor 1): `sin` takes `90°` as `π/2 rad`, and `50 %` as `0.5`.
    AnyDimensionless,
}

/// The stored form of a [`Requirement`]: the argument by its index.
#[derive(Debug, Clone, PartialEq)]
enum Need {
    Any,
    SameKindAs(usize),
    ConvertedTo(Unit),
    AnyDimensionless,
}

/// Whether an argument may be a reading, in a point unit (`20 °C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readings {
    Allowed,
    Rejected,
}

/// What unit one result of a function has.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ResultUnit<'s> {
    /// None: a number (`less`, `isnan`, `exp`).
    Number,
    /// The unit that argument has after its conversion: `maximum`, `copysign`.
    UnitOf(Argument<'s>),
    /// This unit, whatever the arguments' units.
    Unit(Unit),
    /// The product of the arguments' units to these powers: `[(x, 1), (y, 1)]` for `multiply`,
    /// `[(x, 1/2)]` for `sqrt`.
    Product(Vec<(Argument<'s>, Exp)>),
}

/// The stored form of a [`ResultUnit`]: the argument by its index.
#[derive(Debug, Clone, PartialEq)]
enum Gives {
    Number,
    UnitOf(usize),
    Unit(Unit),
    Product(Vec<(usize, Exp)>),
}

/// Builds a [`Signature`] inside the closure given to [`Signature::new`].
pub struct SignatureBuilder<'s> {
    requirements: Vec<(Need, Readings)>,
    results: Vec<Gives>,
    brand: PhantomData<fn(&'s ()) -> &'s ()>,
}

impl<'s> SignatureBuilder<'s> {
    /// Adds an argument with `requirement`, and returns it for later requirements and results
    /// to refer to.
    pub fn argument(&mut self, requirement: Requirement<'s>, readings: Readings) -> Argument<'s> {
        let need = match requirement {
            Requirement::Any => Need::Any,
            Requirement::SameKindAs(a) => Need::SameKindAs(a.index),
            Requirement::ConvertedTo(unit) => Need::ConvertedTo(unit),
            Requirement::AnyDimensionless => Need::AnyDimensionless,
        };
        self.requirements.push((need, readings));
        Argument {
            index: self.requirements.len() - 1,
            brand: PhantomData,
        }
    }

    /// Adds a result with `unit`.
    pub fn result(&mut self, unit: ResultUnit<'s>) {
        let gives = match unit {
            ResultUnit::Number => Gives::Number,
            ResultUnit::UnitOf(a) => Gives::UnitOf(a.index),
            ResultUnit::Unit(unit) => Gives::Unit(unit),
            ResultUnit::Product(args) => {
                Gives::Product(args.into_iter().map(|(a, e)| (a.index, e)).collect())
            }
        };
        self.results.push(gives);
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    General {
        requirements: Vec<(Need, Readings)>,
        results: Vec<Gives>,
    },
    Sum,
    Difference,
}

/// What a function asks of its arguments' units, and what units its results have: the unit
/// rules of a function applied to quantities.
///
/// Built with [`new`](Self::new), argument by argument and result by result, or with
/// [`sum`](Self::sum) and [`difference`](Self::difference), whose rules for readings cannot be
/// written that way.
#[derive(Debug, Clone, PartialEq)]
pub struct Signature(Kind);

impl Signature {
    /// The signature that `build` describes, argument by argument and result by result.
    ///
    /// # Examples
    ///
    /// ```
    /// # use inchworm_quantities::{Readings, Requirement, ResultUnit, Signature};
    /// let maximum = Signature::new(|s| {
    ///     let x = s.argument(Requirement::Any, Readings::Allowed);
    ///     s.argument(Requirement::SameKindAs(x), Readings::Allowed);
    ///     s.result(ResultUnit::UnitOf(x));
    /// });
    /// ```
    ///
    /// An argument cannot leave its closure:
    /// ```compile_fail
    /// # use inchworm_quantities::{Readings, Requirement, Signature};
    /// let mut escaped = None;
    /// Signature::new(|s| escaped = Some(s.argument(Requirement::Any, Readings::Rejected)));
    /// ```
    ///
    /// Nor be used in another signature:
    /// ```compile_fail
    /// # use inchworm_quantities::{Readings, Requirement, ResultUnit, Signature};
    /// Signature::new(|outer| {
    ///     let x = outer.argument(Requirement::Any, Readings::Rejected);
    ///     Signature::new(|inner| inner.result(ResultUnit::UnitOf(x)));
    /// });
    /// ```
    pub fn new(build: impl for<'s> FnOnce(&mut SignatureBuilder<'s>)) -> Self {
        let mut builder = SignatureBuilder {
            requirements: Vec::new(),
            results: Vec::new(),
            brand: PhantomData,
        };
        build(&mut builder);
        Self(Kind::General {
            requirements: builder.requirements,
            results: builder.results,
        })
    }

    /// The signature of `a + b`: a difference added to a difference or to a reading, converted
    /// to its unit (`20 °C + 5 K` is `25 °C`); two readings do not add.
    pub fn sum() -> Self {
        Self(Kind::Sum)
    }

    /// The signature of `a - b`: a difference or a reading less a difference, or a reading less
    /// a reading, which is a difference (`25 °C - 20 °C` is `5 K`); a reading is not taken from
    /// a difference.
    pub fn difference() -> Self {
        Self(Kind::Difference)
    }

    /// How to apply the function to arguments in `units`, where `None` is a plain number
    /// (dimensionless). Partially compatible units convert if `policy` permits them.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::ArgumentCount`] if `units` has not one unit per argument.
    /// Returns [`QuantityError::ReadingArgument`] for a reading where readings are rejected, and
    /// [`QuantityError::ReadingAndDifference`] for a reading and a difference asked to be of
    /// the same kind.
    /// Returns [`QuantityError::ReadingPlusReading`] and
    /// [`QuantityError::DifferenceMinusReading`] for [`sum`](Self::sum) and
    /// [`difference`](Self::difference).
    /// Returns [`QuantityError::Unit`] if a conversion fails (incompatible dimensions, or
    /// partially compatible ones that `policy` does not permit) or a product of units does.
    pub fn plan(
        &self,
        units: &[Option<&Unit>],
        policy: &CompatPolicy,
    ) -> Result<Plan, QuantityError> {
        let expected = match &self.0 {
            Kind::General { requirements, .. } => requirements.len(),
            Kind::Sum | Kind::Difference => 2,
        };
        if units.len() != expected {
            return Err(QuantityError::ArgumentCount {
                expected,
                found: units.len(),
            });
        }
        let one = Unit::Delta(DeltaUnit::dimensionless());
        let units: Vec<&Unit> = units.iter().map(|unit| unit.unwrap_or(&one)).collect();
        match &self.0 {
            Kind::Sum => sum_plan(units[0], units[1], policy).map(Plan::from),
            Kind::Difference => difference_plan(units[0], units[1], policy).map(Plan::from),
            Kind::General {
                requirements,
                results,
            } => general_plan(requirements, results, &units, policy),
        }
    }
}

/// Returns whether `unit` is a point unit, whose quantities are readings.
fn is_reading(unit: &Unit) -> bool {
    matches!(unit, Unit::Point(_))
}

/// The coherent unit of `unit`'s kind, its base units with factor 1 (`rad` for `°`, `1` for `%`),
/// if `unit` is dimensionless.
fn coherent_dimensionless(unit: &Unit) -> Result<Unit, QuantityError> {
    if !unit.dimension().has_dimensionless_signature() {
        return Err(QuantityError::NotDimensionless {
            unit: unit.to_string(),
        });
    }
    let delta = match unit {
        Unit::Delta(delta) => delta,
        Unit::Point(point) => point.delta(),
    };
    Ok(Unit::Delta(delta.to_base()?.1))
}

/// The plan of a signature built with [`Signature::new`]: each argument checked and converted by
/// its requirement, then each result's unit.
fn general_plan(
    requirements: &[(Need, Readings)],
    results: &[Gives],
    units: &[&Unit],
    policy: &CompatPolicy,
) -> Result<Plan, QuantityError> {
    let mut conversions: Vec<Option<Converter>> = Vec::with_capacity(units.len());
    let mut converted: Vec<Cow<'_, Unit>> = Vec::with_capacity(units.len());
    for ((need, readings), &unit) in requirements.iter().zip(units) {
        if *readings == Readings::Rejected && is_reading(unit) {
            return Err(QuantityError::ReadingArgument {
                unit: unit.to_string(),
            });
        }
        let target = match need {
            Need::Any => None,
            Need::ConvertedTo(t) => Some(Cow::Borrowed(t)),
            Need::SameKindAs(i) if is_reading(unit) != is_reading(units[*i]) => {
                return Err(QuantityError::ReadingAndDifference {
                    left: units[*i].to_string(),
                    right: unit.to_string(),
                });
            }
            Need::SameKindAs(i) => Some(Cow::Borrowed(units[*i])),
            Need::AnyDimensionless => Some(Cow::Owned(coherent_dimensionless(unit)?)),
        };
        match target {
            Some(target) => {
                conversions.push(Some(unit.converter_to_with(&target, policy)?));
                converted.push(target);
            }
            None => {
                conversions.push(None);
                converted.push(Cow::Borrowed(unit));
            }
        }
    }
    let outputs = results
        .iter()
        .map(|gives| match gives {
            Gives::Number => Ok(None),
            Gives::UnitOf(i) => Ok(Some(converted[*i].clone().into_owned())),
            Gives::Unit(u) => Ok(Some(u.clone())),
            Gives::Product(factors) => {
                let mut product = Unit::Delta(DeltaUnit::dimensionless());
                for (i, exp) in factors {
                    product = product.try_mul(&converted[*i].try_pow(*exp)?)?;
                }
                Ok(Some(product))
            }
        })
        .collect::<Result<Vec<_>, QuantityError>>()?;
    Ok(Plan {
        conversions,
        outputs,
    })
}

/// How to apply a function to quantities in given units: the conversion to apply to each
/// argument's magnitude first, and the unit of each result.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    conversions: Vec<Option<Converter>>,
    outputs: Vec<Option<Unit>>,
}

impl Plan {
    /// For each argument, the conversion to apply to its magnitude, or `None` to take it as it is.
    pub fn conversions(&self) -> &[Option<Converter>] {
        &self.conversions
    }

    /// For each result, its unit, or `None` for a number.
    pub fn outputs(&self) -> &[Option<Unit>] {
        &self.outputs
    }
}

impl From<BinaryPlan> for Plan {
    fn from(plan: BinaryPlan) -> Self {
        Self {
            conversions: vec![plan.left, plan.right],
            outputs: vec![Some(plan.unit)],
        }
    }
}

#[cfg(test)]
mod tests {
    use inchworm_dimensions::CompatRule;
    use inchworm_units::UnitRegistry;

    use super::*;
    use crate::test_utils::{test_registry, unit};

    /// The plan of `signature` for `units`, parsed in `ureg` (`""` for a plain number), under
    /// `policy`.
    fn plan_in(
        signature: &Signature,
        ureg: &UnitRegistry,
        units: &[&str],
        policy: &CompatPolicy,
    ) -> Result<Plan, QuantityError> {
        let units: Vec<Option<Unit>> = units
            .iter()
            .map(|u| (!u.is_empty()).then(|| unit(ureg, u)))
            .collect();
        let units: Vec<Option<&Unit>> = units.iter().map(Option::as_ref).collect();
        signature.plan(&units, policy)
    }

    /// The plan of `signature` for `units`, parsed in a test registry, under the strict policy.
    fn strict_plan(signature: &Signature, units: &[&str]) -> Result<Plan, QuantityError> {
        plan_in(signature, &test_registry(), units, &CompatPolicy::strict())
    }

    /// The factor and offset of each conversion of `plan`, `None` where there is none.
    fn conversions(plan: &Plan) -> Vec<Option<(f64, f64)>> {
        plan.conversions()
            .iter()
            .map(|c| c.map(|c| (c.factor(), c.offset())))
            .collect()
    }

    /// Each output unit of `plan` as text, `None` for a number.
    fn outputs(plan: &Plan) -> Vec<Option<String>> {
        plan.outputs()
            .iter()
            .map(|u| u.as_ref().map(ToString::to_string))
            .collect()
    }

    fn product() -> Signature {
        Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            let y = s.argument(Requirement::Any, Readings::Rejected);
            s.result(ResultUnit::Product(vec![(x, Exp::ONE), (y, Exp::ONE)]));
        })
    }

    fn sqrt() -> Signature {
        let half = Exp::new(1, 2).unwrap();
        Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            s.result(ResultUnit::Product(vec![(x, half)]));
        })
    }

    fn maximum() -> Signature {
        Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Allowed);
            s.argument(Requirement::SameKindAs(x), Readings::Allowed);
            s.result(ResultUnit::UnitOf(x));
        })
    }

    /// A function of one argument converted to `target`, giving a number: `sin`, `exp`.
    fn converted_to_number(target: Unit) -> Signature {
        Signature::new(|s| {
            s.argument(Requirement::ConvertedTo(target), Readings::Rejected);
            s.result(ResultUnit::Number);
        })
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_string())
    }

    #[test]
    fn a_product_multiplies_the_units_as_they_are() {
        let plan = strict_plan(&product(), &["km", "s"]).unwrap();
        assert_eq!(conversions(&plan), [None, None]);
        assert_eq!(outputs(&plan), [some("s*km")]);
    }

    #[test]
    fn a_product_takes_rational_powers() {
        let plan = strict_plan(&sqrt(), &["m^2"]).unwrap();
        assert_eq!(outputs(&plan), [some("m")]);
    }

    #[test]
    fn a_rejected_reading_is_an_error() {
        let err = strict_plan(&sqrt(), &["degC"]).unwrap_err();
        assert!(
            matches!(err, QuantityError::ReadingArgument { .. }),
            "{err}"
        );
    }

    #[test]
    fn the_same_kind_converts_to_that_unit() {
        let plan = strict_plan(&maximum(), &["km", "m"]).unwrap();
        assert_eq!(conversions(&plan), [None, Some((1e-3, 0.0))]);
        assert_eq!(outputs(&plan), [some("km")]);
        let err = strict_plan(&maximum(), &["m", "s"]).unwrap_err();
        assert!(matches!(err, QuantityError::Unit(_)), "{err}");
    }

    #[test]
    fn the_unit_of_an_argument_is_its_unit_after_conversion() {
        let second = Signature::new(|s| {
            let x = s.argument(Requirement::Any, Readings::Rejected);
            let y = s.argument(Requirement::SameKindAs(x), Readings::Rejected);
            s.result(ResultUnit::UnitOf(y));
        });
        let plan = strict_plan(&second, &["km", "m"]).unwrap();
        assert_eq!(outputs(&plan), [some("km")]);
    }

    #[test]
    fn readings_of_the_same_kind_convert_as_readings() {
        let plan = strict_plan(&maximum(), &["degC", "degF"]).unwrap();
        let [None, Some((factor, offset))] = conversions(&plan)[..] else {
            panic!("expected one conversion, of the second argument");
        };
        assert!((32.0 * factor + offset).abs() < 1e-12); // 32 °F is 0 °C
        assert_eq!(outputs(&plan), [some("degC")]);
    }

    #[test]
    fn a_reading_and_a_difference_are_not_of_the_same_kind() {
        let err = strict_plan(&maximum(), &["degC", "K"]).unwrap_err();
        assert!(
            matches!(err, QuantityError::ReadingAndDifference { .. }),
            "{err}"
        );
    }

    #[test]
    fn a_conversion_checks_the_kind() {
        let ureg = test_registry();
        let strict = CompatPolicy::strict();
        let trig = converted_to_number(unit(&ureg, "rad"));
        let plan = plan_in(&trig, &ureg, &["rad"], &strict).unwrap();
        assert_eq!(conversions(&plan), [Some((1.0, 0.0))]);
        assert_eq!(outputs(&plan), [None]);
        // A length is no angle; a number is one only with a policy.
        assert!(plan_in(&trig, &ureg, &["m"], &strict).is_err());
        let err = plan_in(&trig, &ureg, &["1"], &strict).unwrap_err();
        assert!(err.to_string().contains("partially compatible"), "{err}");
        let permissive = CompatPolicy::strict().allow(CompatRule::AllPartial);
        assert!(plan_in(&trig, &ureg, &["1"], &permissive).is_ok());
    }

    #[test]
    fn a_conversion_normalises_the_numerical_factor() {
        let ureg = test_registry();
        let exp = converted_to_number(unit(&ureg, "1"));
        let plan = plan_in(&exp, &ureg, &["m/km"], &CompatPolicy::strict()).unwrap();
        assert_eq!(conversions(&plan), [Some((1e-3, 0.0))]);
    }

    /// A function of one dimensionless argument of any kind, giving a number: `sin`.
    fn any_dimensionless_to_number() -> Signature {
        Signature::new(|s| {
            s.argument(Requirement::AnyDimensionless, Readings::Rejected);
            s.result(ResultUnit::Number);
        })
    }

    #[test]
    fn a_dimensionless_unit_converts_to_its_coherent_unit() {
        let plan = strict_plan(&any_dimensionless_to_number(), &["m/km"]).unwrap();
        assert_eq!(conversions(&plan), [Some((1e-3, 0.0))]);
        for unit in ["rad", "1", ""] {
            let plan = strict_plan(&any_dimensionless_to_number(), &[unit]).unwrap();
            assert_eq!(conversions(&plan), [Some((1.0, 0.0))], "{unit}");
        }
    }

    #[test]
    fn the_unit_of_a_dimensionless_argument_is_its_coherent_unit() {
        let identity = Signature::new(|s| {
            let x = s.argument(Requirement::AnyDimensionless, Readings::Rejected);
            s.result(ResultUnit::UnitOf(x));
        });
        let plan = strict_plan(&identity, &["m/km"]).unwrap();
        assert_eq!(outputs(&plan), [some("1")]);
    }

    #[test]
    fn a_unit_with_a_dimension_is_not_dimensionless() {
        let err = strict_plan(&any_dimensionless_to_number(), &["m"]).unwrap_err();
        assert!(
            matches!(err, QuantityError::NotDimensionless { .. }),
            "{err}"
        );
    }

    #[test]
    fn a_target_from_another_registry_does_not_convert() {
        // `strict_plan` parses `rad` in a second test registry.
        let trig = converted_to_number(unit(&test_registry(), "rad"));
        let err = strict_plan(&trig, &["rad"]).unwrap_err();
        assert!(matches!(err, QuantityError::Unit(_)), "{err}");
    }

    #[test]
    fn a_plain_number_is_dimensionless() {
        let ureg = test_registry();
        let exp = converted_to_number(unit(&ureg, "1"));
        assert!(plan_in(&exp, &ureg, &[""], &CompatPolicy::strict()).is_ok());
        assert!(strict_plan(&maximum(), &["", ""]).is_ok());
        let err = strict_plan(&maximum(), &["m", ""]).unwrap_err();
        assert!(matches!(err, QuantityError::Unit(_)), "{err}");
    }

    #[test]
    fn the_number_of_units_must_match() {
        let err = strict_plan(&sqrt(), &["m", "m"]).unwrap_err();
        assert!(
            matches!(
                err,
                QuantityError::ArgumentCount {
                    expected: 1,
                    found: 2
                }
            ),
            "{err}"
        );
    }

    #[test]
    fn sums_and_differences_follow_the_rules_of_readings() {
        let (sum, difference) = (Signature::sum(), Signature::difference());
        assert_eq!(
            outputs(&strict_plan(&sum, &["degC", "K"]).unwrap()),
            [some("degC")]
        );
        assert_eq!(
            outputs(&strict_plan(&sum, &["K", "degC"]).unwrap()),
            [some("degC")]
        );
        assert_eq!(
            outputs(&strict_plan(&difference, &["degC", "degF"]).unwrap()),
            [some("K")]
        );
        let err = strict_plan(&sum, &["degC", "degC"]).unwrap_err();
        assert!(
            matches!(err, QuantityError::ReadingPlusReading { .. }),
            "{err}"
        );
        let err = strict_plan(&difference, &["K", "degC"]).unwrap_err();
        assert!(
            matches!(err, QuantityError::DifferenceMinusReading { .. }),
            "{err}"
        );
    }
}
