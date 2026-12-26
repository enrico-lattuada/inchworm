//! [`Converter`]: a reusable conversion between two compatible units or two related scales.

use inchworm_dimensions::{CompatPolicy, Compatibility};
use std::fmt;

use crate::{
    DeltaUnit, PointUnit, Scale, UnitError, UnitRegistryId, atom_ids::check_same_registry,
    factor::Factor,
};

/// A reusable conversion between two compatible units or two related scales: a reading `x`
/// in the source is `apply(x) = x · factor + offset` in the target.
///
/// Built by [`Unit::converter_to`](crate::Unit::converter_to),
/// [`DeltaUnit::converter_to`](crate::DeltaUnit::converter_to), or
/// [`Scale::converter_to`](crate::Scale::converter_to), and validated once, so applying it to
/// many values is a multiply-add each. The offset is non-zero only when a point unit (`degC`,
/// `degF`) is involved, or between two scales whose zeros differ; see
/// [`is_linear`](Self::is_linear).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Converter {
    factor: f64,
    offset: f64,
}

impl Converter {
    /// Builds a converter from a validated `factor` and an `offset` in target units.
    ///
    /// `None` if `offset` is not finite.
    pub(crate) fn new(factor: Factor, offset: f64) -> Option<Self> {
        offset.is_finite().then(|| Self {
            factor: factor.value(),
            offset,
        })
    }

    /// Converts `x` from the source unit or scale to the target: `x · factor + offset`.
    pub fn apply(self, x: f64) -> f64 {
        x * self.factor + self.offset
    }

    /// `true` iff the offset is exactly zero, so `apply(x) == x · factor`.
    ///
    /// A linear conversion can be applied in place, to whole arrays, or composed
    /// multiplicatively with other linear conversions. Check it once, outside a
    /// loop, rather than per value.
    pub fn is_linear(self) -> bool {
        self.offset == 0.0
    }

    /// The factor of [`apply`](Self::apply): `1000` from `km` to `m`, `1.8` from `degC` to
    /// `degF`.
    ///
    /// For applying the conversion to values `apply` cannot take, as `x * factor + offset`.
    pub fn factor(self) -> f64 {
        self.factor
    }

    /// The offset of [`apply`](Self::apply), in target units: `0` unless a point unit is
    /// involved (e.g., `32` from `degC` to `degF`) or the zeros of two scales differ (`250` from
    /// height above an airfield at 250 m to altitude in metres).
    pub fn offset(self) -> f64 {
        self.offset
    }
}

/// One side of a conversion: a delta unit and the origin of its readings.
///
/// A [`DeltaUnit`] is itself with origin `0`; a [`PointUnit`] is its delta
/// with origin `offset`; a [`Scale`] is its unit with the position of its zero
/// above its root's zero as origin. Borrowed, so building a converter clones nothing.
pub(crate) struct Endpoint<'a> {
    /// The delta unit of the readings: their numerical factor and dimension.
    delta: &'a DeltaUnit,
    /// Where `0` of this unit sits, in `delta`'s units.
    origin: f64,
    /// The registry of the unit or scale itself (a point's or a scale's own, not only its
    /// delta's).
    registry_id: Option<UnitRegistryId>,
    /// How this side prints in errors: the point or the scale itself, not its delta.
    unit: &'a dyn fmt::Display,
}

impl<'a> Endpoint<'a> {
    /// Builds an [`Endpoint`] from a [`DeltaUnit`].
    pub(crate) fn of_delta(delta: &'a DeltaUnit) -> Self {
        Endpoint {
            delta,
            origin: 0.0,
            registry_id: delta.registry_id(),
            unit: delta,
        }
    }

    /// Builds an [`Endpoint`] from a [`PointUnit`].
    pub(crate) fn of_point(point: &'a PointUnit) -> Self {
        Endpoint {
            delta: point.delta(),
            origin: point.offset(),
            registry_id: Some(point.registry_id()),
            unit: point,
        }
    }

    /// Builds an [`Endpoint`] from a [`Scale`].
    ///
    /// The origin is measured from the scale's root, so two such endpoints give a meaningful
    /// converter only for scales with the same root; [`Scale::converter_to`] checks it.
    pub(crate) fn of_scale(scale: &'a Scale) -> Self {
        Self {
            delta: scale.unit(),
            origin: scale.origin(),
            registry_id: Some(scale.registry_id()),
            unit: scale,
        }
    }
}

/// Builds the converter from `from` to `to`:
/// `factor = s_from / s_to`, `offset = o_from · factor − o_to`.
///
/// # Errors
///
/// Returns [`UnitError::CrossRegistry`] if the two sides come from different registries.
/// Returns [`UnitError::IncompatibleDimensions`] if their base signatures differ.
/// Returns [`UnitError::PartiallyCompatibleDimensions`] if they share a base signature
/// but are different kinds.
/// Returns [`UnitError::NumericalFactorOutOfRange`] if either unit's numerical factor relative
/// to the base units overflows or underflows.
/// Returns [`UnitError::ConversionOutOfRange`] if the factor or the offset is not representable.
pub(crate) fn converter_between(
    from: Endpoint<'_>,
    to: Endpoint<'_>,
    policy: &CompatPolicy,
) -> Result<Converter, UnitError> {
    check_same_registry(from.registry_id, to.registry_id)?;
    let (left, right) = (from.delta.dimension(), to.delta.dimension());
    match left.compatibility(right) {
        Compatibility::Full => {}
        Compatibility::Partial => {
            if !policy.permits(left, right) {
                return Err(UnitError::PartiallyCompatibleDimensions {
                    left: left.clone(),
                    right: right.clone(),
                });
            }
        }
        Compatibility::Incompatible => {
            return Err(UnitError::IncompatibleDimensions {
                left: left.clone(),
                right: right.clone(),
            });
        }
    }
    let s1 = from.delta.numerical_factor()?;
    let s2 = to.delta.numerical_factor()?;
    let out_of_range = || UnitError::ConversionOutOfRange {
        from: from.unit.to_string(),
        to: to.unit.to_string(),
    };
    let factor = s1.checked_div(s2).ok_or_else(out_of_range)?;
    let offset = from.origin * factor.value() - to.origin;
    Converter::new(factor, offset).ok_or_else(out_of_range)
}

#[cfg(test)]
mod tests {
    use super::*;

    mod new {
        use super::*;

        #[test]
        fn accepts_finite_offset() {
            let converter = Converter::new(Factor::new(2.0).unwrap(), 1.0).unwrap();
            assert_eq!(converter.factor, 2.0);
            assert_eq!(converter.offset, 1.0);
        }

        #[test]
        fn rejects_infinite_offset() {
            assert!(Converter::new(Factor::new(1.0).unwrap(), f64::INFINITY).is_none());
        }

        #[test]
        fn rejects_nan_offset() {
            assert!(Converter::new(Factor::new(1.0).unwrap(), f64::NAN).is_none());
        }
    }

    mod apply {
        use super::*;

        #[test]
        fn scales_without_offset() {
            let converter = Converter {
                factor: 2.0,
                offset: 0.0,
            };
            assert_eq!(converter.apply(3.0), 6.0);
        }

        #[test]
        fn applies_factor_then_offset() {
            let converter = Converter {
                factor: 1.0,
                offset: 273.15,
            };
            assert_eq!(converter.apply(0.0), 273.15);
        }
    }

    mod is_linear {
        use super::*;

        #[test]
        fn true_for_zero_offset() {
            let converter = Converter {
                factor: 1.0,
                offset: 0.0,
            };
            assert!(converter.is_linear())
        }

        #[test]
        fn false_for_nonzero_offset() {
            let converter = Converter {
                factor: 1.0,
                offset: 1.0,
            };
            assert!(!converter.is_linear())
        }

        #[test]
        fn true_for_negative_zero_offset() {
            let converter = Converter {
                factor: 1.0,
                offset: -0.0,
            };
            assert!(converter.is_linear())
        }
    }

    mod factor_and_offset {
        use super::*;

        #[test]
        fn are_those_of_apply() {
            let converter = Converter {
                factor: 1.8,
                offset: 32.0,
            };
            assert_eq!(converter.factor(), 1.8);
            assert_eq!(converter.offset(), 32.0);
            assert_eq!(converter.apply(100.0), 100.0 * 1.8 + 32.0);
        }
    }

    mod converter_between {
        use super::*;
        use crate::{
            DerivedDef, Unit, UnitRegistry,
            test_utils::{assert_close, errors_match, mks_registry},
        };
        use inchworm_dimensions::{CompatRule, DimRegistry};

        #[test]
        fn same_dimension_scales_linearly() {
            let ureg = mks_registry();
            let km = ureg.get("km").unwrap();
            let m = ureg.get("m").unwrap();
            let converter = km.converter_to(&m).unwrap();
            assert_eq!(converter.apply(1.0), 1e3);
            assert!(converter.is_linear());
        }

        #[test]
        fn compound_angular_rate() {
            let ureg = mks_registry();
            let deg_per_h = ureg.parse("deg / h").unwrap();
            let rad_per_s = ureg.parse("rad / s").unwrap();
            let converter = deg_per_h.converter_to(&rad_per_s).unwrap();
            let pi = std::f64::consts::PI;
            assert_close(converter.apply(1.0), pi / 180.0 / 3600.0);
        }

        #[test]
        fn celsius_to_kelvin() {
            let ureg = mks_registry();
            let deg_c = ureg.get("degC").unwrap();
            let kelvin = ureg.get("K").unwrap();
            let converter = deg_c.converter_to(&kelvin).unwrap();
            assert_eq!(converter.apply(0.0), 273.15);
        }

        #[test]
        fn kelvin_to_celsius() {
            let ureg = mks_registry();
            let kelvin = ureg.get("K").unwrap();
            let deg_c = ureg.get("degC").unwrap();
            let converter = kelvin.converter_to(&deg_c).unwrap();
            assert_close(converter.apply(273.15), 0.0);
        }

        #[test]
        fn fahrenheit_to_celsius() {
            let ureg = mks_registry();
            let deg_f = ureg.get("degF").unwrap();
            let deg_c = ureg.get("degC").unwrap();
            let converter = deg_f.converter_to(&deg_c).unwrap();
            assert_close(converter.apply(32.0), 0.0);
            assert_close(converter.apply(212.0), 100.0);
        }

        #[test]
        fn round_trip_is_identity() {
            let ureg = mks_registry();
            let cases = [("degF", "degC"), ("deg / h", "rad / s")];
            let values = [-40.0, 0.0, 32.0, 100.0];
            for (left, right) in cases {
                let a = ureg.parse(left).unwrap();
                let b = ureg.parse(right).unwrap();
                let there = a.converter_to(&b).unwrap();
                let back = b.converter_to(&a).unwrap();
                for x in values {
                    assert_close(back.apply(there.apply(x)), x);
                }
            }
        }

        #[test]
        fn same_point_unit_gives_identity() {
            let ureg = mks_registry();
            let deg_f = ureg.get("degF").unwrap();
            let converter = deg_f.converter_to(&deg_f).unwrap();
            assert!(converter.is_linear());
            assert_eq!(converter.apply(32.0), 32.0);
        }

        #[test]
        fn delta_to_delta_is_linear() {
            let ureg = mks_registry();
            let km_per_h = ureg.parse("km / h").unwrap();
            let m_per_s = ureg.parse("m / s").unwrap();
            let converter = km_per_h.converter_to(&m_per_s).unwrap();
            assert!(converter.is_linear());
            assert_close(converter.apply(3.6), 1.0);
        }

        #[test]
        fn delta_unit_to_point_converts_as_reading() {
            let ureg = mks_registry();
            let delta_deg_f = ureg.get("delta_degF").unwrap();
            let deg_f = ureg.get("degF").unwrap();
            let converter = delta_deg_f.converter_to(&deg_f).unwrap();
            assert!(!converter.is_linear());
            // A delta-unit value is read as a reading from the delta's zero
            // (absolute zero here), not as a difference; see Unit::converter_to
            assert_eq!(converter.apply(10.0), 10.0 - 459.67);
        }

        #[test]
        fn rejects_incompatible_dimensions() {
            let ureg = mks_registry();
            let m = ureg.get("m").unwrap();
            let s = ureg.get("s").unwrap();
            let actual = m.converter_to(&s).unwrap_err();
            let expected = UnitError::IncompatibleDimensions {
                left: m.dimension().clone(),
                right: s.dimension().clone(),
            };
            assert!(errors_match(&actual, &expected));
        }

        #[test]
        fn rejects_partially_compatible_dimensions() {
            let ureg = mks_registry();
            let joule_per_rad = ureg.parse("J / rad").unwrap();
            let joule = ureg.get("J").unwrap();
            let actual = joule_per_rad.converter_to(&joule).unwrap_err();
            let expected = UnitError::PartiallyCompatibleDimensions {
                left: joule_per_rad.dimension().clone(),
                right: joule.dimension().clone(),
            };
            assert!(errors_match(&actual, &expected));
        }

        /// A policy permitting torque (`J/rad`) and energy (`J`), built from unit dimensions.
        fn torque_energy_policy(ureg: &UnitRegistry) -> CompatPolicy {
            let torque = ureg.parse("J / rad").unwrap().dimension().clone();
            let energy = ureg.get("J").unwrap().dimension().clone();
            CompatPolicy::strict().allow(CompatRule::Pair(torque, energy))
        }

        #[test]
        fn permitted_pair_converts_with_radian_as_one() {
            let ureg = mks_registry();
            let policy = torque_energy_policy(&ureg);
            let joule = ureg.get("J").unwrap();
            let cases = [("J / rad", 1.0), ("J / deg", 180.0 / std::f64::consts::PI)];
            for (from, factor) in cases {
                let converter = ureg
                    .parse(from)
                    .unwrap()
                    .converter_to_with(&joule, &policy)
                    .unwrap();
                assert_close(converter.apply(1.0), factor);
            }
        }

        #[test]
        fn permitted_pair_converts_in_both_directions() {
            let ureg = mks_registry();
            let policy = torque_energy_policy(&ureg);
            let joule = ureg.get("J").unwrap();
            let joule_per_rad = ureg.parse("J / rad").unwrap();
            let converter = joule.converter_to_with(&joule_per_rad, &policy).unwrap();
            assert_close(converter.apply(1.0), 1.0);
        }

        #[test]
        fn policy_permits_no_other_pair() {
            let ureg = mks_registry();
            let policy = torque_energy_policy(&ureg);
            let rad_per_s = ureg.parse("rad / s").unwrap();
            let per_s = ureg.parse("1 / s").unwrap();
            let actual = rad_per_s.converter_to_with(&per_s, &policy).unwrap_err();
            assert!(
                matches!(actual, UnitError::PartiallyCompatibleDimensions { .. }),
                "{actual:?}"
            );
        }

        #[test]
        fn policy_never_permits_incompatible_dimensions() {
            let ureg = mks_registry();
            let policy = CompatPolicy::strict().allow(CompatRule::AllPartial);
            let m = ureg.get("m").unwrap();
            let s = ureg.get("s").unwrap();
            let actual = m.converter_to_with(&s, &policy).unwrap_err();
            assert!(
                matches!(actual, UnitError::IncompatibleDimensions { .. }),
                "{actual:?}"
            );
        }

        #[test]
        fn rejects_units_from_another_registry() {
            let ureg_1 = mks_registry();
            let ureg_2 = mks_registry();
            let m_1 = ureg_1.get("m").unwrap();
            let m_2 = ureg_2.get("m").unwrap();
            let actual = m_1.converter_to(&m_2).unwrap_err();
            let expected = UnitError::CrossRegistry {
                left: m_1.registry_id().unwrap(),
                right: m_2.registry_id().unwrap(),
            };
            assert!(errors_match(&actual, &expected));
        }

        #[test]
        fn rejects_dimensionless_units_from_another_registry() {
            let mut ureg_1 = UnitRegistry::new("test-ureg-1", DimRegistry::new("test-reg-1"));
            ureg_1
                .add_derived(
                    DerivedDef::new("percent", "perc", &DeltaUnit::dimensionless()).factor(100.0),
                )
                .unwrap();
            let mut ureg_2 = UnitRegistry::new("test-ureg-2", DimRegistry::new("test-reg-2"));
            ureg_2
                .add_derived(
                    DerivedDef::new("percent", "perc", &DeltaUnit::dimensionless()).factor(100.0),
                )
                .unwrap();
            let perc_1 = ureg_1.get("perc").unwrap();
            let perc_2 = ureg_2.get("perc").unwrap();
            let actual = perc_1.converter_to(&perc_2).unwrap_err();
            let expected = UnitError::CrossRegistry {
                left: perc_1.registry_id().unwrap(),
                right: perc_2.registry_id().unwrap(),
            };
            assert!(errors_match(&actual, &expected));
        }

        #[test]
        fn accepts_bare_dimensionless_with_any_registry() {
            let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
            ureg.add_derived(
                DerivedDef::new("percent", "perc", &DeltaUnit::dimensionless()).factor(100.0),
            )
            .unwrap();
            let perc = ureg.get("perc").unwrap();
            let converter = Unit::Delta(DeltaUnit::dimensionless()).converter_to(&perc);
            assert!(converter.is_ok());
        }

        #[test]
        fn propagates_numerical_factor_out_of_range() {
            let mut ureg = mks_registry();
            ureg.add_derived(DerivedDef::from_expr("huge", "huge", "m").factor(1e200))
                .unwrap();
            let huge2 = ureg.parse("huge^2").unwrap();
            let m2 = ureg.parse("m^2").unwrap();
            let actual = huge2.converter_to(&m2).unwrap_err();
            let expected = UnitError::NumericalFactorOutOfRange {
                unit: huge2.to_string(),
            };
            assert!(errors_match(&actual, &expected));
        }

        #[test]
        fn rejects_conversion_out_of_range() {
            let mut ureg = mks_registry();
            let huge = ureg
                .add_derived(DerivedDef::from_expr("huge", "huge", "m").factor(1e200))
                .unwrap();
            let tiny = ureg
                .add_derived(DerivedDef::from_expr("tiny", "tiny", "m").factor(1e-200))
                .unwrap();
            let actual = huge.converter_to(&tiny).unwrap_err();
            let expected = UnitError::ConversionOutOfRange {
                from: huge.to_string(),
                to: tiny.to_string(),
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    mod properties {
        use crate::{
            DeltaUnit, UnitRegistry,
            test_utils::{assert_close, build, exponent, mks_registry},
        };
        use inchworm_dimensions::Exp;
        use proptest::prelude::*;

        /// Pairs of interchangeable symbols: same dimension, different numerical factor.
        const GROUPS: &[[&str; 2]] = &[
            ["m", "km"],
            ["s", "h"],
            ["rad", "deg"],
            ["K", "delta_degF"],
            ["kg", "g"],
        ];

        /// The point units of `mks_registry`, converted pairwise.
        const POINTS: &[&str] = &["K", "degC", "degF"];

        /// A group, the member chosen for units `a`, `b`, and `c`, and a shared exponent.
        type UnitPower = ([&'static str; 2], bool, bool, bool, Exp);

        /// Up to four factors, each a group with a member choice for units `a`, `b`
        /// and `c` and a shared exponent, so the three units are compatible by
        /// construction.
        fn compatible_factors() -> impl Strategy<Value = Vec<UnitPower>> {
            prop::collection::vec(
                (
                    prop::sample::select(GROUPS),
                    any::<bool>(),
                    any::<bool>(),
                    any::<bool>(),
                    exponent(),
                ),
                0..=4,
            )
        }

        /// One side of a compatible triple: each factor's group member chosen by
        /// `pick`, with the factor's exponent.
        fn side(
            ureg: &UnitRegistry,
            factors: &[UnitPower],
            pick: impl Fn(&UnitPower) -> bool,
        ) -> DeltaUnit {
            let chosen: Vec<(&str, Exp)> = factors
                .iter()
                .map(|factor| (factor.0[pick(factor) as usize], factor.4))
                .collect();
            build(ureg, &chosen)
        }

        proptest! {
            #[test]
            fn round_trips(fs in compatible_factors(), x in -1e6..1e6f64) {
                let ureg = mks_registry();
                let a = side(&ureg, &fs, |f| f.1);
                let b = side(&ureg, &fs, |f| f.2);
                let there = a.converter_to(&b).unwrap();
                let back = b.converter_to(&a).unwrap();
                assert_close(back.apply(there.apply(x)), x);
            }

            #[test]
            fn composes(fs in compatible_factors(), x in -1e6..1e6f64) {
                let ureg = mks_registry();
                let a = side(&ureg, &fs, |f| f.1);
                let b = side(&ureg, &fs, |f| f.2);
                let c = side(&ureg, &fs, |f| f.3);
                let b_to_c = b.converter_to(&c).unwrap();
                let a_to_b = a.converter_to(&b).unwrap();
                let a_to_c = a.converter_to(&c).unwrap();
                assert_close(b_to_c.apply(a_to_b.apply(x)), a_to_c.apply(x));
            }

            #[test]
            fn identity_is_exact(fs in compatible_factors(), x in -1e6..1e6f64) {
                let ureg = mks_registry();
                let a = side(&ureg, &fs, |f| f.1);
                let identity = a.converter_to(&a).unwrap();
                prop_assert!(identity.is_linear());
                prop_assert_eq!(identity.apply(x), x);
            }

            #[test]
            fn agrees_with_to_base(fs in compatible_factors()) {
                let ureg = mks_registry();
                let a = side(&ureg, &fs, |f| f.1);
                let (factor, base) = a.to_base().unwrap();
                // exact: base's numerical factor is a product of 1s, so the conversion factor is
                // factor / 1.0
                prop_assert_eq!(a.converter_to(&base).unwrap().apply(1.0), factor);
            }

            #[test]
            fn point_round_trips(
                from in prop::sample::select(POINTS),
                to in prop::sample::select(POINTS),
                x in -1e6..1e6f64
            ) {
                let ureg = mks_registry();
                let from_unit = ureg.get(from).unwrap();
                let to_unit = ureg.get(to).unwrap();
                let there = from_unit.converter_to(&to_unit).unwrap();
                let back = to_unit.converter_to(&from_unit).unwrap();
                assert_close(back.apply(there.apply(x)), x);
            }
        }
    }
}
