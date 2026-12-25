//! [`Factor`]: how a derived unit relates to its definition.

use inchworm_dimensions::Exp;

/// How a derived unit relates to its definition: `1 unit = factor × definition`.
///
/// Always positive, finite, and normal (not subnormal), so it keeps full f64 precision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Factor(f64);

impl Factor {
    /// The identity factor.
    pub(crate) const ONE: Self = Self(1.0);

    /// `None` if `value` is zero, negative, subnormal, infinite, or NaN.
    pub(crate) fn new(value: f64) -> Option<Self> {
        (value > 0.0 && value.is_normal()).then_some(Self(value))
    }

    /// The value of the factor.
    pub(crate) fn value(self) -> f64 {
        self.0
    }
}

// ---- algebra ----
impl Factor {
    /// Multiplies `self` by `rhs`; `None` if the product is out of range.
    pub(crate) fn checked_mul(self, rhs: Self) -> Option<Self> {
        Self::new(self.value() * rhs.value())
    }

    /// Divides `self` by `rhs`; `None` if the quotient is out of range.
    ///
    /// A true division, not `self × rhs⁻¹`: `x / x` is exactly `1` in IEEE
    /// arithmetic, so equal factors give exactly the identity.
    pub(crate) fn checked_div(self, rhs: Self) -> Option<Self> {
        Self::new(self.value() / rhs.value())
    }

    /// Raises `self` to `e`; `None` if the power is out of range.
    pub(crate) fn checked_pow(self, e: Exp) -> Option<Self> {
        Self::new(self.value().powf(e.to_f64()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod new {
        use super::*;

        #[test]
        fn accepts_positive_finite_value() {
            let factor = Factor::new(42.0);
            assert!(factor.is_some());
        }

        #[test]
        fn accepts_min_positive() {
            let factor = Factor::new(f64::MIN_POSITIVE);
            assert!(factor.is_some());
        }

        #[test]
        fn rejects_subnormal() {
            let factor = Factor::new(f64::MIN_POSITIVE / 2.0);
            assert!(factor.is_none());
        }

        #[test]
        fn rejects_zero() {
            let factor = Factor::new(0.0);
            assert!(factor.is_none());
        }

        #[test]
        fn rejects_negative() {
            let factor = Factor::new(-1.0);
            assert!(factor.is_none());
        }

        #[test]
        fn rejects_nan() {
            let factor = Factor::new(f64::NAN);
            assert!(factor.is_none());
        }

        #[test]
        fn rejects_infinity() {
            let factor = Factor::new(f64::INFINITY);
            assert!(factor.is_none());
        }
    }

    mod checked_mul {
        use super::*;

        #[test]
        fn one_is_identity() {
            let factor = Factor(42.0);
            assert_eq!(factor.checked_mul(Factor::ONE), Some(factor));
        }

        #[test]
        fn returns_product() {
            assert_eq!(Factor(2.0).checked_mul(Factor(3.0)), Some(Factor(6.0)));
        }

        #[test]
        fn rejects_overflow() {
            let factor = Factor(1e200);
            assert!(factor.checked_mul(factor).is_none())
        }

        #[test]
        fn rejects_underflow_to_zero() {
            let factor = Factor(1e-200);
            assert!(factor.checked_mul(factor).is_none())
        }

        #[test]
        fn rejects_underflow_to_subnormal() {
            assert!(Factor(1e-154).checked_mul(Factor(1e-155)).is_none())
        }
    }

    mod checked_div {
        use super::*;

        #[test]
        fn returns_quotient() {
            assert_eq!(Factor(6.0).checked_div(Factor(3.0)), Some(Factor(2.0)));
        }

        #[test]
        fn equal_factors_give_exactly_one() {
            assert_eq!(Factor(3.0).checked_div(Factor(3.0)), Some(Factor::ONE));
        }

        #[test]
        fn rejects_overflow() {
            assert!(Factor(1e200).checked_div(Factor(1e-200)).is_none());
        }

        #[test]
        fn rejects_underflow() {
            assert!(Factor(1e-200).checked_div(Factor(1e200)).is_none());
        }
    }

    mod checked_pow {
        use super::*;

        #[test]
        fn returns_pow_of_factor() {
            let factor = Factor(1e6);
            assert_eq!(
                factor.checked_pow(Exp::new(1, 2).unwrap()),
                Some(Factor(1e3))
            );
        }

        #[test]
        fn zero_gives_one() {
            let factor = Factor(42.0);
            assert_eq!(factor.checked_pow(Exp::ZERO), Some(Factor::ONE));
        }

        #[test]
        fn minus_one_gives_reciprocal() {
            let factor = Factor(2.0);
            assert_eq!(factor.checked_pow(Exp::int(-1)), Some(Factor(0.5)));
        }

        #[test]
        fn rejects_overflow() {
            let factor = Factor(1e200);
            assert!(factor.checked_pow(Exp::int(2)).is_none())
        }

        #[test]
        fn rejects_negative_exponent_overflow() {
            let factor = Factor(1e-200);
            assert!(factor.checked_pow(Exp::int(-2)).is_none())
        }
    }
}
