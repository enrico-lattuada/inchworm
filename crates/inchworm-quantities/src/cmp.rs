//! Physical comparison of quantities, in base units: `1 km` is close to `1000 m`, and longer
//! than `500 m`. Values on a scale compare on the root scale their zeros are placed on.

use std::cmp::Ordering;

use inchworm_dimensions::CompatPolicy;
use inchworm_units::{Scale, Unit};

use crate::{Magnitude, Quantity, QuantityError, ScaleValue, scale_value::in_scale_unit};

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

/// The root `scale` places its zero on, directly or through other scales; `scale` itself if
/// it is a root.
fn root_scale(scale: &Scale) -> Scale {
    let mut root = scale.clone();
    while let Some(reference) = root.reference() {
        root = reference;
    }
    root
}

impl<M: Magnitude> ScaleValue<M> {
    /// The order of `self` and `other`, compared on the root scale both are placed on. Take a
    /// scale in feet with its zero at `250` on a scale in metres: `1000` on the first is
    /// greater than `500` on the second.
    ///
    /// `None` if they are not comparable: on scales whose zeros are not placed on a common
    /// scale, or if a magnitude does not order (NaN). Values that differ only by rounding are
    /// not `Equal`; see [`is_close`](Self::is_close).
    pub fn physical_cmp(&self, other: &Self) -> Option<Ordering>
    where
        M::Output: PartialOrd,
    {
        let (left, right, _) = self.on_root_scale(other).ok()?;
        left.partial_cmp(&right)
    }

    /// The magnitudes of `self` and `other` on the root scale both are placed on, and that
    /// scale. Take a scale in feet with its zero at `250` on a scale in metres, which has no
    /// reference: `1000` on the first and `500` on the second are `554.8` and `500` on the
    /// second, in either order.
    ///
    /// [`physical_cmp`](Self::physical_cmp) and [`is_close`](Self::is_close) compare these
    /// magnitudes. It is public for a magnitude they do not take, one whose conversion is not
    /// an `f64` or does not order, to be compared in the same way.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::Unit`] wrapping whatever [`Scale::converter_to`] returns, such
    /// as [`UnitError::UnrelatedScales`](inchworm_units::UnitError::UnrelatedScales) if the
    /// zeros of the two scales are not placed on a common scale.
    pub fn on_root_scale(
        &self,
        other: &Self,
    ) -> Result<(M::Output, M::Output, Scale), QuantityError> {
        // Checked between the two scales given, so that an error names them and not the root.
        self.scale().converter_to(other.scale())?;
        // Comparing on the root, not on either operand's scale, makes the result the same
        // whichever operand comes first.
        let root = root_scale(self.scale());
        let left = self.magnitude().convert(self.scale().converter_to(&root)?);
        let right = other
            .magnitude()
            .convert(other.scale().converter_to(&root)?);
        Ok((left, right, root))
    }
}

impl<M: Magnitude<Output = f64>> ScaleValue<M> {
    /// Whether `self` and `other` are no further apart than `tolerance`: `|a − b| ≤ tolerance`,
    /// with both values read on the root scale they are placed on and the tolerance converted
    /// to its unit. Take a scale in feet with its zero at `250` on a scale in metres: `1000`
    /// on the first and `555` on the second are `0.2 m` apart, so they are close within `1 ft`
    /// and not within `0.5 ft`.
    ///
    /// The tolerance is a quantity, and there is no relative one: a fraction of a magnitude
    /// depends on where the zero of the scale is, so the answer would change with the scale
    /// the values are written on. To compare relative to a chosen zero, take
    /// [`since_scale_zero`](Self::since_scale_zero) of both values on that scale and use
    /// [`Quantity::is_close`].
    ///
    /// No compatibility policy takes part: the tolerance converts to the unit of the scales or
    /// it does not.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::Unit`] wrapping whatever [`Scale::converter_to`] returns, such
    /// as [`UnitError::UnrelatedScales`](inchworm_units::UnitError::UnrelatedScales) if the
    /// zeros of the two scales are not placed on a common scale.
    /// Returns [`QuantityError::ReadingArgument`] if `tolerance` is a reading in a point unit.
    /// Returns [`QuantityError::Unit`] if `tolerance` does not convert to the unit of the
    /// scales, such as with incompatible dimensions (`1 s` for two values on scales in metres).
    /// Returns [`QuantityError::InvalidTolerance`] if `tolerance` is negative or not a number.
    pub fn is_close(&self, other: &Self, tolerance: &Quantity<M>) -> Result<bool, QuantityError> {
        let (left, right, root) = self.on_root_scale(other)?;
        let tolerance = in_scale_unit(tolerance, &root)?;
        if tolerance.is_nan() || tolerance < 0.0 {
            return Err(QuantityError::InvalidTolerance {
                tolerance: format!("{tolerance} {}", root.unit()),
            });
        }
        Ok((left - right).abs() <= tolerance)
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

    mod quantity {
        use super::*;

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

    mod scale_value {
        use super::*;
        use crate::test_utils::{scale, scales_registry};
        use inchworm_units::UnitError;

        fn v(ureg: &UnitRegistry, magnitude: f64, name: &str) -> ScaleValue<f64> {
            ScaleValue::new(magnitude, scale(ureg, name))
        }

        mod on_root_scale {
            use super::*;
            use crate::test_utils::assert_close;

            #[test]
            fn gives_both_magnitudes_on_the_root_scale_in_either_order() {
                let ureg = scales_registry();
                // The zero of `aal` is at 250 alt, and 1000 ft are 304.8 m.
                let (height, altitude) = (v(&ureg, 1000.0, "aal"), v(&ureg, 500.0, "alt"));
                let (left, right, root) = height.on_root_scale(&altitude).unwrap();
                assert_close(left, 554.8);
                assert_close(right, 500.0);
                assert_eq!(root, scale(&ureg, "alt"));

                let (left, right, root) = altitude.on_root_scale(&height).unwrap();
                assert_close(left, 500.0);
                assert_close(right, 554.8);
                assert_eq!(root, scale(&ureg, "alt"));
            }

            #[test]
            fn reads_two_values_on_one_scale_on_its_root() {
                let ureg = scales_registry();
                let (low, high) = (v(&ureg, 0.0, "aal"), v(&ureg, 1000.0, "aal"));
                let (left, right, root) = low.on_root_scale(&high).unwrap();
                assert_close(left, 250.0);
                assert_close(right, 554.8);
                assert_eq!(root, scale(&ureg, "alt"));
            }

            #[test]
            fn rejects_unrelated_scales() {
                let ureg = scales_registry();
                let (height, position) = (v(&ureg, 1.0, "aal"), v(&ureg, 1.0, "pos"));
                let err = height.on_root_scale(&position).unwrap_err();
                assert!(
                    matches!(
                        &err,
                        QuantityError::Unit(UnitError::UnrelatedScales { left, right })
                            if left == "aal" && right == "pos"
                    ),
                    "{err:?}"
                );
            }
        }

        mod physical_cmp {
            use super::*;

            #[test]
            fn orders_values_on_one_scale() {
                let ureg = scales_registry();
                let cases = [
                    (1000.0, 400.0, Ordering::Greater),
                    (400.0, 400.0, Ordering::Equal),
                    (400.0, 1000.0, Ordering::Less),
                ];
                for (a, b, expected) in cases {
                    let (a, b) = (v(&ureg, a, "aal"), v(&ureg, b, "aal"));
                    assert_eq!(a.physical_cmp(&b), Some(expected), "{a}, {b}");
                }
            }

            #[test]
            fn orders_values_on_related_scales() {
                let ureg = scales_registry();
                // The zero of `aal` is at 250 alt, and the zero of `twr` at 100 aal.
                let cases = [
                    (1000.0, "aal", 500.0, "alt", Ordering::Greater),
                    (0.0, "aal", 250.0, "alt", Ordering::Equal),
                    (0.0, "aal", 251.0, "alt", Ordering::Less),
                    (1.0, "twr", 100.0, "aal", Ordering::Greater),
                    (0.0, "twr", 100.0, "aal", Ordering::Equal),
                    (0.0, "twr", 101.0, "aal", Ordering::Less),
                ];
                for (a, a_scale, b, b_scale, expected) in cases {
                    let (a, b) = (v(&ureg, a, a_scale), v(&ureg, b, b_scale));
                    assert_eq!(a.physical_cmp(&b), Some(expected), "{a}, {b}");
                }
            }

            #[test]
            fn is_antisymmetric() {
                let ureg = scales_registry();
                let (a, b) = (v(&ureg, 1000.0, "aal"), v(&ureg, 500.0, "alt"));
                assert_eq!(
                    a.physical_cmp(&b).map(Ordering::reverse),
                    b.physical_cmp(&a)
                );
            }

            #[test]
            fn is_equal_for_one_value_read_on_two_scales() {
                let ureg = scales_registry();
                // Neither value comes back exactly from the root scale: `149.5 aal`, read on
                // `alt` and then on `aal` again, is `149.4999999999999`.
                for (magnitude, name) in [(149.5, "aal"), (1.0, "twr")] {
                    let value = v(&ureg, magnitude, name);
                    let on_root = value.to(&scale(&ureg, "alt")).unwrap();
                    assert_eq!(
                        value.physical_cmp(&on_root),
                        Some(Ordering::Equal),
                        "{value}"
                    );
                    assert_eq!(
                        on_root.physical_cmp(&value),
                        Some(Ordering::Equal),
                        "{value}"
                    );
                }
            }

            #[test]
            fn does_not_order_values_on_unrelated_scales() {
                let ureg = scales_registry();
                let (altitude, position) = (v(&ureg, 1.0, "alt"), v(&ureg, 2.0, "pos"));
                assert_eq!(altitude.physical_cmp(&position), None);
            }

            #[test]
            fn does_not_order_nan() {
                let ureg = scales_registry();
                let (nan, value) = (v(&ureg, f64::NAN, "aal"), v(&ureg, 1.0, "aal"));
                assert_eq!(nan.physical_cmp(&value), None);
            }

            #[test]
            fn promotes_integer_magnitudes() {
                let ureg = scales_registry();
                let a = ScaleValue::new(1000_i64, scale(&ureg, "aal"));
                let b = ScaleValue::new(554_i64, scale(&ureg, "alt"));
                assert_eq!(a.physical_cmp(&b), Some(Ordering::Greater));
            }
        }

        mod is_close {
            use super::*;

            /// `1000 aal` and `555 alt`: `1000 aal` is `554.8 alt`, so they are 0.2 m apart.
            fn two_values(ureg: &UnitRegistry) -> (ScaleValue<f64>, ScaleValue<f64>) {
                (v(ureg, 1000.0, "aal"), v(ureg, 555.0, "alt"))
            }

            #[test]
            fn bounds_the_difference_of_two_values() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                assert!(a.is_close(&b, &q(&ureg, 0.25, "m")).unwrap());
                assert!(!a.is_close(&b, &q(&ureg, 0.15, "m")).unwrap());
            }

            #[test]
            fn converts_the_tolerance() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                // 1 ft is 0.3048 m, and 0.5 ft is 0.1524 m.
                assert!(a.is_close(&b, &q(&ureg, 1.0, "ft")).unwrap());
                assert!(!a.is_close(&b, &q(&ureg, 0.5, "ft")).unwrap());
            }

            #[test]
            fn is_symmetric() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                for tolerance in [q(&ureg, 0.25, "m"), q(&ureg, 0.15, "m")] {
                    assert_eq!(
                        a.is_close(&b, &tolerance).unwrap(),
                        b.is_close(&a, &tolerance).unwrap()
                    );
                }
            }

            #[test]
            fn is_exact_for_one_value_read_on_two_scales() {
                let ureg = scales_registry();
                let no_tolerance = q(&ureg, 0.0, "m");
                for (magnitude, name) in [(149.5, "aal"), (1.0, "twr")] {
                    let value = v(&ureg, magnitude, name);
                    let on_root = value.to(&scale(&ureg, "alt")).unwrap();
                    assert!(value.is_close(&on_root, &no_tolerance).unwrap(), "{value}");
                    assert!(on_root.is_close(&value, &no_tolerance).unwrap(), "{value}");
                }
            }

            #[test]
            fn is_false_for_nan() {
                let ureg = scales_registry();
                let (nan, value) = (v(&ureg, f64::NAN, "aal"), v(&ureg, 1.0, "aal"));
                assert!(!nan.is_close(&value, &q(&ureg, 1.0, "m")).unwrap());
                assert!(!nan.is_close(&nan, &q(&ureg, 1.0, "m")).unwrap());
            }

            #[test]
            fn rejects_unrelated_scales() {
                let ureg = scales_registry();
                let (height, position) = (v(&ureg, 1.0, "aal"), v(&ureg, 1.0, "pos"));
                let err = height.is_close(&position, &q(&ureg, 1.0, "m")).unwrap_err();
                assert!(
                    matches!(
                        &err,
                        QuantityError::Unit(UnitError::UnrelatedScales { left, right })
                            if left == "aal" && right == "pos"
                    ),
                    "{err:?}"
                );
            }

            #[test]
            fn rejects_a_tolerance_of_another_dimension() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                let err = a.is_close(&b, &q(&ureg, 1.0, "s")).unwrap_err();
                assert!(
                    matches!(
                        err,
                        QuantityError::Unit(UnitError::IncompatibleDimensions { .. })
                    ),
                    "{err:?}"
                );
            }

            #[test]
            fn rejects_a_reading_as_tolerance() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                let err = a.is_close(&b, &q(&ureg, 1.0, "degC")).unwrap_err();
                assert!(
                    matches!(&err, QuantityError::ReadingArgument { unit } if unit == "degC"),
                    "{err:?}"
                );
            }

            #[test]
            fn rejects_a_negative_tolerance() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                let err = a.is_close(&b, &q(&ureg, -1.0, "ft")).unwrap_err();
                assert!(
                    matches!(
                        &err,
                        QuantityError::InvalidTolerance { tolerance } if tolerance == "-0.3048 m"
                    ),
                    "{err:?}"
                );
            }

            #[test]
            fn rejects_a_tolerance_that_is_not_a_number() {
                let ureg = scales_registry();
                let (a, b) = two_values(&ureg);
                let err = a.is_close(&b, &q(&ureg, f64::NAN, "m")).unwrap_err();
                assert!(
                    matches!(
                        &err,
                        QuantityError::InvalidTolerance { tolerance } if tolerance == "NaN m"
                    ),
                    "{err:?}"
                );
            }

            #[test]
            fn ignores_the_compatibility_policy() {
                let _lock = crate::test_utils::lock_global();
                let ureg = scales_registry();
                let _scope = crate::CompatScope::allow(crate::CompatRule::AllPartial);
                let (a, b) = two_values(&ureg);
                let err = a.is_close(&b, &q(&ureg, 1.0, "m rad")).unwrap_err();
                assert!(
                    matches!(
                        err,
                        QuantityError::Unit(UnitError::PartiallyCompatibleDimensions { .. })
                    ),
                    "{err:?}"
                );
            }
        }
    }
}
