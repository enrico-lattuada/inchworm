//! Values on a scale: a magnitude and the scale it is read on (`1500 alt`).

use inchworm_units::{DeltaUnit, Scale, Unit};

use crate::{Magnitude, Quantity, QuantityError};

/// A value on a scale: a magnitude and the [`Scale`] it is read on, such as an altitude of
/// `1500` on a scale in metres with its zero at mean sea level.
///
/// A scale value is not a [`Quantity`]: it says where something lies from the zero of its
/// scale, so two of them do not add up and none can be multiplied by a number. The quantity
/// that separates a value from the zero is [`since_scale_zero`](Self::since_scale_zero).
///
/// There is no equality (`==`). The same value has a different magnitude on each scale of
/// its family, so comparing magnitude and scale would tell apart two ways of writing one
/// value. Read [`magnitude`](Self::magnitude) and [`scale`](Self::scale) to compare the two
/// parts yourself.
///
/// ```compile_fail
/// # use inchworm_quantities::ScaleValue;
/// fn same(a: &ScaleValue<f64>, b: &ScaleValue<f64>) -> bool {
///     a == b
/// }
/// ```
#[derive(Debug, Clone)]
pub struct ScaleValue<M> {
    magnitude: M,
    scale: Scale,
}

impl<M> ScaleValue<M> {
    /// The value `magnitude` on `scale`.
    pub fn new(magnitude: M, scale: Scale) -> Self {
        Self { magnitude, scale }
    }

    /// The magnitude, counted from the zero of [`scale`](Self::scale) in the scale's unit.
    pub fn magnitude(&self) -> &M {
        &self.magnitude
    }

    /// The scale the magnitude is read on.
    pub fn scale(&self) -> &Scale {
        &self.scale
    }
}

impl<M: Magnitude> ScaleValue<M> {
    /// This value read on `target`. Take a scale in feet with its zero at `250` on a scale in
    /// metres: `1000` on the first is `554.8` on the second.
    ///
    /// No compatibility policy takes part: two scales are related or they are not.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::Unit`] wrapping whatever [`Scale::converter_to`] returns, such
    /// as [`UnitError::UnrelatedScales`](inchworm_units::UnitError::UnrelatedScales) if the
    /// zeros of the two scales are not placed on a common scale.
    pub fn to(&self, target: &Scale) -> Result<ScaleValue<M::Output>, QuantityError> {
        let converter = self.scale().converter_to(target)?;
        let magnitude = self.magnitude().convert(converter);
        Ok(ScaleValue::new(magnitude, target.clone()))
    }

    /// The value that lies `quantity` above the zero of `scale`: `304.8 m` from the zero of a
    /// scale in feet is `1000` on that scale.
    ///
    /// The quantity is converted to the scale's unit. Where the scale's zero is placed plays
    /// no part.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::ReadingArgument`] if `quantity` is a reading in a point unit.
    /// Returns [`QuantityError::Unit`] if `quantity` does not convert to the scale's unit, such
    /// as with incompatible dimensions (`5 s` from the zero of a scale in metres).
    pub fn from_scale_zero(
        quantity: &Quantity<M>,
        scale: &Scale,
    ) -> Result<ScaleValue<M::Output>, QuantityError> {
        let converter = difference_unit(quantity)?.converter_to(scale.unit())?;
        let magnitude = quantity.magnitude().convert(converter);
        Ok(ScaleValue {
            magnitude,
            scale: scale.clone(),
        })
    }
}

impl<M: Clone> ScaleValue<M> {
    /// The quantity that separates this value from the zero of its scale: the same magnitude,
    /// in the scale's unit. `1000` on a scale in feet is `1000 ft` from its zero.
    ///
    /// The result depends on the scale, since each scale has its own zero: convert with
    /// [`to`](Self::to) first to choose which zero to measure from.
    /// [`from_scale_zero`](Self::from_scale_zero) is the way back.
    pub fn since_scale_zero(&self) -> Quantity<M> {
        Quantity::new(self.magnitude().clone(), self.scale.unit().clone())
    }
}

/// The unit of `quantity`, where a difference is required.
///
/// # Errors
///
/// Returns [`QuantityError::ReadingArgument`] if `quantity` is a reading in a point unit.
pub(crate) fn difference_unit<M>(quantity: &Quantity<M>) -> Result<&DeltaUnit, QuantityError> {
    match quantity.unit() {
        Unit::Delta(delta) => Ok(delta),
        Unit::Point(point) => Err(QuantityError::ReadingArgument {
            unit: point.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{assert_close, scale, scales_registry, unit};
    use inchworm_units::UnitError;

    mod to {
        use super::*;

        #[test]
        fn reads_the_value_on_a_related_scale() {
            let ureg = scales_registry();
            let (alt, aal) = (scale(&ureg, "alt"), scale(&ureg, "aal"));
            // The zero of `aal` is at 250 alt, and 1000 ft are 304.8 m.
            let on_alt = ScaleValue::new(1000.0, aal.clone()).to(&alt).unwrap();
            assert_close(*on_alt.magnitude(), 554.8);
            assert_eq!(on_alt.scale(), &alt);

            let on_aal = ScaleValue::new(554.8, alt).to(&aal).unwrap();
            assert_close(*on_aal.magnitude(), 1000.0);
            assert_eq!(on_aal.scale(), &aal);
        }

        #[test]
        fn keeps_the_magnitude_on_the_same_scale() {
            let ureg = scales_registry();
            let aal = scale(&ureg, "aal");
            let value = ScaleValue::new(1000.0, aal.clone()).to(&aal).unwrap();
            assert_close(*value.magnitude(), 1000.0);
            assert_eq!(value.scale(), &aal);
        }

        #[test]
        fn converts_an_integer_magnitude_to_a_float() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000_i64, scale(&ureg, "aal"));
            let on_alt: ScaleValue<f64> = value.to(&scale(&ureg, "alt")).unwrap();
            assert_close(*on_alt.magnitude(), 554.8);
        }

        #[test]
        fn rejects_an_unrelated_scale() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "alt"));
            let err = value.to(&scale(&ureg, "pos")).unwrap_err();
            assert!(
                matches!(
                    &err,
                    QuantityError::Unit(UnitError::UnrelatedScales { left, right })
                        if left == "alt" && right == "pos"
                ),
                "{err:?}"
            );
        }
    }

    mod from_scale_zero {
        use super::*;

        #[test]
        fn keeps_the_magnitude_of_a_quantity_in_the_scale_unit() {
            let ureg = scales_registry();
            let aal = scale(&ureg, "aal");
            let height = Quantity::new(1000.0, unit(&ureg, "ft"));
            let value = ScaleValue::from_scale_zero(&height, &aal).unwrap();
            assert_close(*value.magnitude(), 1000.0);
            assert_eq!(value.scale(), &aal);
        }

        #[test]
        fn converts_the_quantity_to_the_scale_unit() {
            let ureg = scales_registry();
            let aal = scale(&ureg, "aal");
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let value = ScaleValue::from_scale_zero(&height, &aal).unwrap();
            assert_close(*value.magnitude(), 1000.0);
            assert_eq!(value.scale(), &aal);
        }

        #[test]
        fn converts_an_integer_magnitude_to_a_float() {
            let ureg = scales_registry();
            let height = Quantity::new(3_i64, unit(&ureg, "km"));
            let value: ScaleValue<f64> =
                ScaleValue::from_scale_zero(&height, &scale(&ureg, "alt")).unwrap();
            assert_close(*value.magnitude(), 3000.0);
        }

        #[test]
        fn rejects_a_quantity_of_another_dimension() {
            let ureg = scales_registry();
            let duration = Quantity::new(5.0, unit(&ureg, "s"));
            let err = ScaleValue::from_scale_zero(&duration, &scale(&ureg, "alt")).unwrap_err();
            assert!(
                matches!(
                    err,
                    QuantityError::Unit(UnitError::IncompatibleDimensions { .. })
                ),
                "{err:?}"
            );
        }

        #[test]
        fn rejects_a_reading() {
            let ureg = scales_registry();
            let reading = Quantity::new(20.0, unit(&ureg, "degC"));
            let err = ScaleValue::from_scale_zero(&reading, &scale(&ureg, "alt")).unwrap_err();
            assert!(
                matches!(&err, QuantityError::ReadingArgument { unit } if unit == "degC"),
                "{err:?}"
            );
        }
    }

    mod since_scale_zero {
        use super::*;

        #[test]
        fn is_the_magnitude_in_the_scale_unit() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            assert_eq!(
                value.since_scale_zero(),
                Quantity::new(1000.0, unit(&ureg, "ft"))
            );
        }

        #[test]
        fn ignores_where_the_zero_is_placed() {
            let ureg = scales_registry();
            // The zero of `aal` is at 250 alt: the value at that zero is still 0 ft from it.
            let value = ScaleValue::new(0.0, scale(&ureg, "aal"));
            assert_eq!(
                value.since_scale_zero(),
                Quantity::new(0.0, unit(&ureg, "ft"))
            );
        }

        #[test]
        fn keeps_an_integer_magnitude() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000_i64, scale(&ureg, "aal"));
            assert_eq!(
                value.since_scale_zero(),
                Quantity::new(1000_i64, unit(&ureg, "ft"))
            );
        }

        #[test]
        fn is_undone_by_from_scale_zero() {
            let ureg = scales_registry();
            let aal = scale(&ureg, "aal");
            let value = ScaleValue::new(1000.0, aal.clone());
            let back = ScaleValue::from_scale_zero(&value.since_scale_zero(), &aal).unwrap();
            assert_close(*back.magnitude(), 1000.0);
            assert_eq!(back.scale(), &aal);
        }
    }
}
