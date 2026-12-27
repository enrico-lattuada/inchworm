//! Parsing quantities and scale values from text: a magnitude, whitespace, then a unit
//! expression or the name of a scale.

use std::str::FromStr;

use inchworm_units::{DeltaUnit, Unit, UnitRegistry};

use crate::{Quantity, QuantityError, ScaleValue};

impl<M: FromStr> Quantity<M> {
    /// Parses `src` in `ureg`: a magnitude, whitespace, then a unit expression
    /// (`"9.81 m/s^2"`, `"-3.2e-4 km"`, `"20 degC"`). Without a unit (`"3"`), the quantity is
    /// dimensionless. Surrounding whitespace is ignored.
    ///
    /// The whitespace after the magnitude is required: in `"1e3m"` the number would be
    /// ambiguous.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::InvalidMagnitude`] if the text before the first whitespace is
    /// not a magnitude of type `M` (`"9.81m"`, or `"2.5"` for an integer magnitude).
    /// Returns [`QuantityError::Unit`] wrapping the error of
    /// [`UnitRegistry::parse`] if the rest is not a unit expression.
    pub fn parse(ureg: &UnitRegistry, src: &str) -> Result<Self, QuantityError> {
        let src = src.trim();
        let (number, expr) = src.split_once(char::is_whitespace).unwrap_or((src, ""));
        let magnitude = number
            .parse::<M>()
            .map_err(|_| QuantityError::InvalidMagnitude {
                text: number.into(),
            })?;
        let unit = if expr.trim().is_empty() {
            Unit::Delta(DeltaUnit::dimensionless())
        } else {
            ureg.parse(expr.trim())?
        };
        Ok(Self::new(magnitude, unit))
    }
}

impl<M: FromStr> ScaleValue<M> {
    /// Parses `src` in `ureg`: a magnitude, whitespace, then the name, the symbol or an alias
    /// of a scale (`"1500 alt"`, `"-3.2e-4 altitude"`). Surrounding whitespace is ignored.
    ///
    /// Unlike a quantity, a value on a scale always names its scale: there is no scale to
    /// assume for a magnitude alone.
    ///
    /// # Errors
    ///
    /// Returns [`QuantityError::InvalidMagnitude`] if the text before the first whitespace is
    /// not a magnitude of type `M` (`"1500alt"`, or `"2.5"` for an integer magnitude).
    /// Returns [`QuantityError::MissingScale`] if nothing follows the magnitude (`"1500"`).
    /// Returns [`QuantityError::Unit`] wrapping the error of [`UnitRegistry::parse_scale`] if
    /// the rest is not a scale: [`UnitError::NotAScale`](inchworm_units::UnitError::NotAScale)
    /// for a unit (`"1500 m"`),
    /// [`UnitError::UnknownScale`](inchworm_units::UnitError::UnknownScale) otherwise.
    pub fn parse(ureg: &UnitRegistry, src: &str) -> Result<Self, QuantityError> {
        let src = src.trim();
        let (number, name) = src.split_once(char::is_whitespace).unwrap_or((src, ""));
        let magnitude = number
            .parse::<M>()
            .map_err(|_| QuantityError::InvalidMagnitude {
                text: number.into(),
            })?;
        if name.trim().is_empty() {
            return Err(QuantityError::MissingScale { text: src.into() });
        }
        let scale = ureg.parse_scale(name)?;
        Ok(Self::new(magnitude, scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{assert_close, scale, scales_registry, test_registry, unit};
    use inchworm_units::UnitError;

    mod quantity {
        use super::*;

        #[test]
        fn reads_the_magnitude_and_the_unit() {
            let ureg = test_registry();
            let cases = [
                ("5 km", 5.0, "km"),
                ("9.81 m/s^2", 9.81, "m/s^2"),
                ("-3.2e-4 m", -3.2e-4, "m"),
                ("1.5 m / s", 1.5, "m/s"),
                ("  2 s  ", 2.0, "s"),
            ];
            for (src, magnitude, expr) in cases {
                let q: Quantity<f64> = Quantity::parse(&ureg, src).unwrap();
                assert_close(*q.magnitude(), magnitude);
                assert_eq!(q.unit(), &unit(&ureg, expr), "{src}");
            }
        }

        #[test]
        fn reads_readings() {
            let ureg = test_registry();
            let q: Quantity<f64> = Quantity::parse(&ureg, "20 degC").unwrap();
            assert!(matches!(q.unit(), Unit::Point(_)));
        }

        #[test]
        fn without_a_unit_is_dimensionless() {
            let ureg = test_registry();
            let q: Quantity<f64> = Quantity::parse(&ureg, "3").unwrap();
            assert_close(*q.magnitude(), 3.0);
            assert_eq!(q.unit(), &Unit::Delta(DeltaUnit::dimensionless()));
        }

        #[test]
        fn reads_integer_magnitudes() {
            let ureg = test_registry();
            let q: Quantity<i64> = Quantity::parse(&ureg, "5 km").unwrap();
            assert_eq!(*q.magnitude(), 5);
        }

        #[test]
        fn rejects_text_that_is_not_a_magnitude() {
            let ureg = test_registry();
            for (src, text) in [("9.81m", "9.81m"), ("abc m", "abc"), ("", "")] {
                let err = Quantity::<f64>::parse(&ureg, src).unwrap_err();
                assert!(
                    matches!(&err, QuantityError::InvalidMagnitude { text: t } if t == text),
                    "{src}: {err:?}"
                );
            }
        }

        #[test]
        fn rejects_a_magnitude_of_the_wrong_type() {
            let ureg = test_registry();
            let err = Quantity::<i64>::parse(&ureg, "2.5 m").unwrap_err();
            assert!(
                matches!(&err, QuantityError::InvalidMagnitude { text } if text == "2.5"),
                "{err:?}"
            );
        }

        #[test]
        fn reports_unit_errors() {
            let ureg = test_registry();
            let err = Quantity::<f64>::parse(&ureg, "5 parsec").unwrap_err();
            assert!(
                matches!(err, QuantityError::Unit(UnitError::UnknownUnit { .. })),
                "{err:?}"
            );
        }
    }

    mod scale_value {
        use super::*;

        #[test]
        fn reads_the_magnitude_and_the_scale() {
            let ureg = scales_registry();
            let cases = [
                ("1500 alt", 1500.0, "alt"),
                ("1500 altitude", 1500.0, "alt"),
                ("-3.2e-4 aal", -3.2e-4, "aal"),
                ("  2 \t pos  ", 2.0, "pos"),
            ];
            for (src, magnitude, name) in cases {
                let value: ScaleValue<f64> = ScaleValue::parse(&ureg, src).unwrap();
                assert_close(*value.magnitude(), magnitude);
                assert_eq!(value.scale(), &scale(&ureg, name), "{src}");
            }
        }

        #[test]
        fn reads_integer_magnitudes() {
            let ureg = scales_registry();
            let value: ScaleValue<i64> = ScaleValue::parse(&ureg, "1500 alt").unwrap();
            assert_eq!(*value.magnitude(), 1500);
        }

        #[test]
        fn rejects_text_that_is_not_a_magnitude() {
            let ureg = scales_registry();
            for (src, text) in [
                ("1500alt", "1500alt"),
                ("alt", "alt"),
                ("abc alt", "abc"),
                ("", ""),
            ] {
                let err = ScaleValue::<f64>::parse(&ureg, src).unwrap_err();
                assert!(
                    matches!(&err, QuantityError::InvalidMagnitude { text: t } if t == text),
                    "{src}: {err:?}"
                );
            }
        }

        #[test]
        fn rejects_a_magnitude_of_the_wrong_type() {
            let ureg = scales_registry();
            let err = ScaleValue::<i64>::parse(&ureg, "2.5 alt").unwrap_err();
            assert!(
                matches!(&err, QuantityError::InvalidMagnitude { text } if text == "2.5"),
                "{err:?}"
            );
        }

        #[test]
        fn rejects_a_magnitude_without_a_scale() {
            let ureg = scales_registry();
            for src in ["1500", "  1500\t"] {
                let err = ScaleValue::<f64>::parse(&ureg, src).unwrap_err();
                assert!(
                    matches!(&err, QuantityError::MissingScale { text } if text == "1500"),
                    "{src}: {err:?}"
                );
            }
        }

        #[test]
        fn says_that_a_unit_is_not_a_scale() {
            let ureg = scales_registry();
            let err = ScaleValue::<f64>::parse(&ureg, "1500 m").unwrap_err();
            assert!(
                matches!(
                    &err,
                    QuantityError::Unit(UnitError::NotAScale { name, .. }) if name == "m"
                ),
                "{err:?}"
            );
        }

        #[test]
        fn rejects_an_unknown_scale() {
            let ureg = scales_registry();
            let err = ScaleValue::<f64>::parse(&ureg, "1500 parsec").unwrap_err();
            assert!(
                matches!(
                    &err,
                    QuantityError::Unit(UnitError::UnknownScale { name, .. }) if name == "parsec"
                ),
                "{err:?}"
            );
        }
    }
}
