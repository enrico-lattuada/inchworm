//! Parsing quantities from text: a magnitude, whitespace, then a unit expression.

use std::str::FromStr;

use inchworm_units::{DeltaUnit, Unit, UnitRegistry};

use crate::{Quantity, QuantityError};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{assert_close, test_registry, unit};
    use inchworm_units::UnitError;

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
