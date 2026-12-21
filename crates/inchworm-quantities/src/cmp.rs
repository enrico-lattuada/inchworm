//! Physical comparison of quantities, in base units: `1 km` is close to `1000 m`, and longer
//! than `500 m`.

use std::cmp::Ordering;

use inchworm_dimensions::CompatPolicy;
use inchworm_units::Unit;

use crate::{Magnitude, Quantity};

impl<M: Magnitude> Quantity<M> {
    /// The order of `self` and `other` as physical quantities, compared in base units:
    /// `1 km` is greater than `500 m`, and `0 °C` than `0 °F`.
    ///
    /// `None` if they are not comparable: of different kinds (a reading and a difference),
    /// of dimensions that are not fully compatible (torque and energy, whatever the
    /// [compatibility policy](crate::CompatPolicy)), or if a magnitude does not order (NaN).
    /// Values that differ only by rounding are not `Equal`; see [`is_close`](Self::is_close).
    pub fn physical_cmp(&self, other: &Self) -> Option<Ordering>
    where
        M::Output: PartialOrd,
    {
        let (left, right) = self.in_common_base_units(other)?;
        left.partial_cmp(&right)
    }

    /// The base units of this quantity's unit; for a reading, those of its delta unit.
    fn base_unit(&self) -> Option<Unit> {
        let delta = match self.unit() {
            Unit::Delta(delta) => delta,
            Unit::Point(point) => point.delta(),
        };
        Some(Unit::Delta(delta.to_base().ok()?.1))
    }

    /// The magnitudes of `self` and `other` in the same base units, which
    /// [`physical_cmp`](Self::physical_cmp) and [`is_close`](Self::is_close) compare: `1 km` and
    /// `500 m` as `1000` and `500`. `None` if the two are not comparable: of different kinds, of
    /// dimensions that are not fully compatible, or not convertible.
    pub fn in_common_base_units(&self, other: &Self) -> Option<(M::Output, M::Output)> {
        // Comparing in base units, not in either operand's unit, makes the result the same
        // whichever operand comes first.
        let base = self.base_unit()?;
        if matches!(self.unit(), Unit::Point(_)) != matches!(other.unit(), Unit::Point(_)) {
            return None;
        }
        let left = self.magnitude_in(&base, &CompatPolicy::strict()).ok()?;
        let right = other.magnitude_in(&base, &CompatPolicy::strict()).ok()?;
        Some((left, right))
    }
}

impl<M: Magnitude<Output = f64>> Quantity<M> {
    /// Whether `self` and `other` are the same physical quantity within a tolerance, compared
    /// in base units like [`physical_cmp`](Self::physical_cmp):
    /// `|a − b| ≤ max(rtol × max(|a|, |b|), atol)`.
    /// `atol` is in base units (metres for lengths); it matters only near zero.
    ///
    /// `false` for quantities that are not comparable.
    pub fn is_close(&self, other: &Self, rtol: f64, atol: f64) -> bool {
        match self.in_common_base_units(other) {
            Some((a, b)) => (a - b).abs() <= atol.max(rtol * a.abs().max(b.abs())),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{test_registry, unit};
    use inchworm_units::UnitRegistry;

    fn q(ureg: &UnitRegistry, magnitude: f64, expr: &str) -> Quantity<f64> {
        Quantity::new(magnitude, unit(ureg, expr))
    }

    mod eq {
        use super::*;

        #[test]
        fn is_structural() {
            let ureg = test_registry();
            assert_eq!(q(&ureg, 1.0, "km"), q(&ureg, 1.0, "km"));
            assert_ne!(q(&ureg, 1.0, "km"), q(&ureg, 1000.0, "m"));
        }
    }

    mod physical_cmp {
        use super::*;

        #[test]
        fn orders_across_units() {
            let ureg = test_registry();
            let cases = [
                (q(&ureg, 1.0, "km"), q(&ureg, 500.0, "m"), Ordering::Greater),
                (q(&ureg, 1.0, "km"), q(&ureg, 1000.0, "m"), Ordering::Equal),
                (q(&ureg, 1.0, "m"), q(&ureg, 1.0, "km"), Ordering::Less),
            ];
            for (a, b, expected) in cases {
                assert_eq!(a.physical_cmp(&b), Some(expected));
            }
        }

        #[test]
        fn is_antisymmetric() {
            let ureg = test_registry();
            let (a, b) = (q(&ureg, 1.0, "km"), q(&ureg, 500.0, "m"));
            assert_eq!(
                a.physical_cmp(&b).map(Ordering::reverse),
                b.physical_cmp(&a)
            );
        }

        #[test]
        fn orders_readings_on_the_absolute_scale() {
            let ureg = test_registry();
            let (celsius, fahrenheit) = (q(&ureg, 0.0, "degC"), q(&ureg, 0.0, "degF"));
            assert_eq!(celsius.physical_cmp(&fahrenheit), Some(Ordering::Greater));
        }

        #[test]
        fn does_not_order_incomparable_quantities() {
            let ureg = test_registry();
            let cases = [
                (q(&ureg, 1.0, "m"), q(&ureg, 1.0, "s")),
                (q(&ureg, 1.0, "rad/s"), q(&ureg, 1.0, "1/s")),
                (q(&ureg, 0.0, "degC"), q(&ureg, 273.15, "K")),
                (q(&ureg, f64::NAN, "m"), q(&ureg, 1.0, "m")),
            ];
            for (a, b) in cases {
                assert_eq!(a.physical_cmp(&b), None, "{} {}", a.unit(), b.unit());
            }
        }

        #[test]
        fn ignores_the_compatibility_policy() {
            let _lock = crate::test_utils::lock_global();
            let ureg = test_registry();
            let _scope = crate::CompatScope::allow(crate::CompatRule::AllPartial);
            let (a, b) = (q(&ureg, 1.0, "rad/s"), q(&ureg, 1.0, "1/s"));
            assert_eq!(a.physical_cmp(&b), None);
        }

        #[test]
        fn promotes_integer_magnitudes() {
            let ureg = test_registry();
            let a = Quantity::new(1_i64, unit(&ureg, "km"));
            let b = Quantity::new(999_i64, unit(&ureg, "m"));
            assert_eq!(a.physical_cmp(&b), Some(Ordering::Greater));
        }
    }

    mod is_close {
        use super::*;

        #[test]
        fn tolerates_rounding() {
            let ureg = test_registry();
            // 32 °F is 273.15000000000003 K once absolute: not exactly 0 °C.
            let (celsius, fahrenheit) = (q(&ureg, 0.0, "degC"), q(&ureg, 32.0, "degF"));
            assert_ne!(celsius.physical_cmp(&fahrenheit), Some(Ordering::Equal));
            assert!(celsius.is_close(&fahrenheit, 1e-12, 0.0));
        }

        #[test]
        fn uses_the_absolute_tolerance_near_zero() {
            let ureg = test_registry();
            let (tiny, zero) = (q(&ureg, 1e-15, "m"), q(&ureg, 0.0, "m"));
            assert!(!tiny.is_close(&zero, 1e-9, 0.0));
            assert!(tiny.is_close(&zero, 1e-9, 1e-12));
        }

        #[test]
        fn is_false_for_incomparable_quantities() {
            let ureg = test_registry();
            assert!(!q(&ureg, 1.0, "m").is_close(&q(&ureg, 1.0, "s"), 1.0, 1.0));
        }
    }
}
