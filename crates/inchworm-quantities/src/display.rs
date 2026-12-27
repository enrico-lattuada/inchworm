//! Displaying quantities and scale values: the magnitude, a space, then the unit
//! (`9.81 m/s^2`) or the scale (`1500 alt`).

use std::fmt;

use inchworm_units::Unit;

use crate::{Quantity, ScaleValue};

/// The magnitude, a space, then the unit (`9.81 m/s^2`); a dimensionless quantity shows its
/// magnitude alone (`3`). Formatting options apply to the magnitude: `{:.3}` gives
/// `9.810 m/s^2`, and a width pads the magnitude only.
///
/// For an `f64` magnitude, [`Quantity::parse`] reads the output back to an equal quantity.
///
/// With {:#}, the unit is shown in its pretty form (`9.81 m/s²`), which [`Quantity::parse`] also reads.
impl<M: fmt::Display> fmt::Display for Quantity<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.magnitude(), f)?;
        match self.unit() {
            Unit::Delta(delta) if delta.factors().is_empty() => Ok(()),
            unit if f.alternate() => write!(f, " {unit:#}"),
            unit => write!(f, " {unit}"),
        }
    }
}

/// The magnitude, a space, then the symbol of the scale (`1500 alt`). Formatting options
/// apply to the magnitude: `{:.1}` gives `1500.0 alt`, and a width pads the magnitude only.
///
/// For an `f64` magnitude, [`ScaleValue::parse`] reads the output back to the same magnitude
/// on the same scale.
impl<M: fmt::Display> fmt::Display for ScaleValue<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.magnitude(), f)?;
        write!(f, " {}", self.scale())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{scale, scales_registry, test_registry, unit};

    mod quantity {
        use super::*;

        #[test]
        fn shows_the_magnitude_and_the_unit() {
            let ureg = test_registry();
            let cases = [
                (Quantity::new(9.81, unit(&ureg, "m/s^2")), "9.81 m/s^2"),
                (Quantity::new(20.0, unit(&ureg, "degC")), "20 degC"),
                (Quantity::new(3.0, unit(&ureg, "1")), "3"),
            ];
            for (q, expected) in cases {
                assert_eq!(q.to_string(), expected);
            }
        }

        #[test]
        fn applies_formatting_options_to_the_magnitude() {
            let ureg = test_registry();
            let q = Quantity::new(9.81, unit(&ureg, "m/s^2"));
            assert_eq!(format!("{q:.3}"), "9.810 m/s^2");
            assert_eq!(format!("{q:>6}"), "  9.81 m/s^2");
        }

        #[test]
        fn is_read_back_by_parse() {
            let ureg = test_registry();
            let cases = [
                (0.1 + 0.2, "km/s"),
                (-3.2e-4, "m^(1/2)"),
                (1e21, "1/s"),
                (20.0, "degC"),
                (3.0, "1"),
            ];
            for (magnitude, expr) in cases {
                let q = Quantity::new(magnitude, unit(&ureg, expr));
                let read: Quantity<f64> = Quantity::parse(&ureg, &q.to_string()).unwrap();
                assert_eq!(read, q, "{q}");
            }
        }

        #[test]
        fn alternate_form_is_pretty() {
            let ureg = test_registry();
            let q = Quantity::new(9.81, unit(&ureg, "m/s^2"));
            assert_eq!(format!("{q:#}"), "9.81 m/s\u{b2}");
            assert_eq!(format!("{q:#.1}"), "9.8 m/s\u{b2}");
        }

        #[test]
        fn alternate_form_is_read_back_by_parse() {
            let ureg = test_registry();
            for expr in ["m/s^2", "km*s", "m^(1/2)", "degC"] {
                let q = Quantity::new(2.5, unit(&ureg, expr));
                let read: Quantity<f64> = Quantity::parse(&ureg, &format!("{q:#}")).unwrap();
                assert_eq!(read, q, "{q:#}");
            }
        }
    }

    mod scale_value {
        use super::*;

        #[test]
        fn shows_the_magnitude_and_the_scale_symbol() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1500.5, scale(&ureg, "altitude"));
            assert_eq!(value.to_string(), "1500.5 alt");
        }

        #[test]
        fn applies_formatting_options_to_the_magnitude() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1500.5, scale(&ureg, "alt"));
            assert_eq!(format!("{value:.2}"), "1500.50 alt");
            assert_eq!(format!("{value:>8}"), "  1500.5 alt");
        }

        #[test]
        fn alternate_form_is_the_same() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1500.5, scale(&ureg, "alt"));
            assert_eq!(format!("{value:#}"), "1500.5 alt");
        }

        #[test]
        fn is_read_back_by_parse() {
            let ureg = scales_registry();
            for (magnitude, name) in [(0.1 + 0.2, "alt"), (-3.2e-4, "aal"), (1e21, "pos")] {
                let value = ScaleValue::new(magnitude, scale(&ureg, name));
                let read: ScaleValue<f64> = ScaleValue::parse(&ureg, &value.to_string()).unwrap();
                assert_eq!(read.magnitude(), value.magnitude(), "{value}");
                assert_eq!(read.scale(), value.scale(), "{value}");
            }
        }
    }
}
