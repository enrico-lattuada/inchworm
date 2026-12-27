//! Rational exponents ([`Exp`]) with overflow-checked arithmetic.
//!
//! Every [`Exp`] is stored in lowest terms with a positive denominator. Arithmetic comes in
//! two forms: fallible methods (`try_add`, `try_sub`, `try_mul`, `try_neg`, `try_recip`)
//! returning
//! [`DimensionError::ExponentOverflow`](crate::DimensionError::ExponentOverflow)
//! or [`DimensionError::ZeroDenominator`](crate::DimensionError::ZeroDenominator),
//! and operators (`+ - *`, unary `-`) that panic on overflow instead of wrapping.

use crate::error::{DimensionError, unwrap_or_panic};

/// A rational exponent, always stored in lowest terms with `den > 0`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Exp {
    num: i64,
    den: i64,
}

impl Exp {
    /// The additive identity: exponent `0`.
    pub const ZERO: Self = Self { num: 0, den: 1 };
    /// The multiplicative identity: exponent `1`.
    pub const ONE: Self = Self { num: 1, den: 1 };

    /// Constructs a new rational exponent with the specified numerator and denominator.
    ///
    /// # Errors
    ///
    /// Returns [`DimensionError::ZeroDenominator`] if the denominator is zero.
    /// Returns [`DimensionError::ExponentOverflow`] if reducing to lowest terms and
    /// normalizing the sign would overflow [`i64`].
    ///
    /// # Examples
    /// ```
    /// use inchworm_dimensions::Exp;
    ///
    /// let exp = Exp::new(2, 3).unwrap();
    /// assert_eq!(Exp::new(4, 6).unwrap(), exp);
    /// ```
    pub fn new(num: i64, den: i64) -> Result<Self, DimensionError> {
        if den == 0 {
            return Err(DimensionError::ZeroDenominator);
        }
        Self::new_from_i128(i128::from(num), i128::from(den))
    }

    /// Constructs a new integer exponent.
    ///
    /// # Examples
    /// ```
    /// use inchworm_dimensions::Exp;
    ///
    /// let exp = Exp::int(2);
    /// assert_eq!(Exp::new(4, 2).unwrap(), exp);
    /// ```
    pub const fn int(n: i64) -> Self {
        Self { num: n, den: 1 }
    }

    /// The numerator of the rational exponent.
    pub fn num(&self) -> i64 {
        self.num
    }

    /// The denominator of the rational exponent.
    pub fn den(&self) -> i64 {
        self.den
    }

    /// Returns `true` if `self` is equal to the additive identity.
    pub fn is_zero(&self) -> bool {
        *self == Self::ZERO
    }

    /// Returns `true` if `self` is equal to the multiplicative identity.
    pub fn is_one(&self) -> bool {
        *self == Self::ONE
    }

    /// Returns `true` if `self` is integer.
    pub fn is_int(&self) -> bool {
        self.den() == 1
    }

    /// Returns a lossy floating-point approximation of this rational exponent.
    ///
    /// `num/den` values near [`i64::MAX`]/[`i64::MIN`] lose precision in the
    /// conversion to `f64`.
    pub fn to_f64(&self) -> f64 {
        self.num() as f64 / self.den() as f64
    }
}

impl From<i64> for Exp {
    fn from(value: i64) -> Self {
        Self::int(value)
    }
}

// ---- algebra ----
impl Exp {
    fn new_from_i128(num: i128, den: i128) -> Result<Self, DimensionError> {
        if den == 0 {
            return Err(DimensionError::ZeroDenominator);
        }
        if num == i128::MIN || den == i128::MIN {
            return Err(DimensionError::ExponentOverflow);
        }
        let gcd = gcd128(num.unsigned_abs(), den.unsigned_abs()) as i128;
        let den_sign = if den < 0 { -1 } else { 1 };
        let new_num = den_sign * num / gcd;
        let new_den = den_sign * den / gcd;
        if new_num < i128::from(i64::MIN)
            || new_num > i128::from(i64::MAX)
            || new_den < i128::from(i64::MIN)
            || new_den > i128::from(i64::MAX)
        {
            return Err(DimensionError::ExponentOverflow);
        }
        debug_assert!(new_den > 0, "denominator must be positive at this point");
        debug_assert_eq!(
            gcd128(new_num.unsigned_abs(), new_den.unsigned_abs()),
            1,
            "numerator/denominator must already be in lowest terms at this point"
        );
        Ok(Self {
            num: new_num as i64,
            den: new_den as i64,
        })
    }

    /// Adds `rhs` to `self`.
    ///
    /// # Errors
    ///
    /// Returns [`DimensionError::ExponentOverflow`] if overflow occurs in `self + rhs`
    ///
    /// # Examples
    /// ```
    /// use inchworm_dimensions::Exp;
    /// use inchworm_dimensions::DimensionError;
    ///
    /// let exp = Exp::new(1, 4).unwrap();
    /// let rhs = Exp::new(3, 4).unwrap();
    /// assert_eq!(exp.try_add(rhs).unwrap(), Exp::int(1));
    ///
    /// let overflowing_rhs = Exp::new(i64::MAX, 1).unwrap();
    /// assert!(matches!(exp.try_add(overflowing_rhs), Err(DimensionError::ExponentOverflow)))
    /// ```
    pub fn try_add(self, rhs: Self) -> Result<Self, DimensionError> {
        // With self=a/b and rhs=c/d, new_den=b*d and new_num=a*d+c*b
        let new_den = i128::from(self.den) * i128::from(rhs.den);
        let ad = i128::from(self.num) * i128::from(rhs.den);
        let cb = i128::from(self.den) * i128::from(rhs.num);
        let new_num = ad.checked_add(cb).ok_or(DimensionError::ExponentOverflow)?;
        Self::new_from_i128(new_num, new_den)
    }

    /// Multiplies `self` by `rhs`.
    ///
    /// # Errors
    ///
    /// Returns [`DimensionError::ExponentOverflow`] if overflow occurs in `self * rhs`
    ///
    /// # Examples
    /// ```
    /// use inchworm_dimensions::Exp;
    /// use inchworm_dimensions::DimensionError;
    ///
    /// let exp = Exp::new(1, 2).unwrap();
    /// let rhs = Exp::new(2, 3).unwrap();
    /// assert_eq!(exp.try_mul(rhs).unwrap(), Exp::new(1, 3).unwrap());
    ///
    /// let overflowing_rhs = Exp::new(1, i64::MAX).unwrap();
    /// assert!(matches!(exp.try_mul(overflowing_rhs), Err(DimensionError::ExponentOverflow)))
    /// ```
    pub fn try_mul(self, rhs: Self) -> Result<Self, DimensionError> {
        let new_num = i128::from(self.num) * i128::from(rhs.num);
        let new_den = i128::from(self.den) * i128::from(rhs.den);
        Self::new_from_i128(new_num, new_den)
    }

    /// Negates `self`.
    ///
    /// # Errors
    ///
    /// Returns [`DimensionError::ExponentOverflow`] if overflow occurs in `-self`
    pub fn try_neg(self) -> Result<Self, DimensionError> {
        self.try_mul(Self::int(-1))
    }

    /// Subtracts `rhs` from `self`.
    ///
    /// # Errors
    ///
    /// Returns [`DimensionError::ExponentOverflow`] if overflow occurs in `self - rhs`.
    pub fn try_sub(self, rhs: Self) -> Result<Self, DimensionError> {
        self.try_add(rhs.try_neg()?)
    }

    /// The reciprocal, `1 / self`.
    ///
    /// # Errors
    ///
    /// Returns [`DimensionError::ZeroDenominator`] if the resulting denominator is zero.
    /// Returns [`DimensionError::ExponentOverflow`] if reciprocating would overflow [`i64`].
    pub fn try_recip(self) -> Result<Self, DimensionError> {
        Self::new(self.den, self.num)
    }
}

// ---- operators ----
/// Delegates to [`Exp::try_add`].
///
/// # Panics
///
/// Panics with the error message if `self + rhs` overflows.
impl std::ops::Add for Exp {
    type Output = Exp;
    #[track_caller]
    fn add(self, rhs: Self) -> Self::Output {
        unwrap_or_panic(self.try_add(rhs))
    }
}

/// Delegates to [`Exp::try_sub`].
///
/// # Panics
///
/// Panics with the error message if `self - rhs` overflows.
impl std::ops::Sub for Exp {
    type Output = Exp;
    #[track_caller]
    fn sub(self, rhs: Self) -> Self::Output {
        unwrap_or_panic(self.try_sub(rhs))
    }
}

/// Delegates to [`Exp::try_mul`].
///
/// # Panics
///
/// Panics with the error message if `self * rhs` overflows.
impl std::ops::Mul for Exp {
    type Output = Exp;
    #[track_caller]
    fn mul(self, rhs: Self) -> Self::Output {
        unwrap_or_panic(self.try_mul(rhs))
    }
}

/// Delegates to [`Exp::try_neg`].
///
/// # Panics
///
/// Panics with the error message if `-self` overflows.
impl std::ops::Neg for Exp {
    type Output = Exp;
    #[track_caller]
    fn neg(self) -> Self::Output {
        unwrap_or_panic(self.try_neg())
    }
}

// ---- test utils ----
impl Exp {
    #[cfg(test)]
    pub(crate) fn raw(num: i64, den: i64) -> Self {
        Self { num, den }
    }
}

// Computes the greatest common divisor of `a` and `b`.
pub(crate) fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Computes the greatest common divisor of `a` and `b` for u128 input.
fn gcd128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::errors_match;

    mod new {
        use super::*;

        #[test]
        fn normalization() {
            let cases = [
                ((2, 4), (1, 2)),
                ((1, -2), (-1, 2)),
                ((0, 3), (0, 1)),
                ((0, -8), (0, 1)),
                ((14, -42), (-1, 3)),
                ((-18, -24), (3, 4)),
                ((-7, 3), (-7, 3)),
                ((i64::MAX, 1), (i64::MAX, 1)),
                ((i64::MIN, 1), (i64::MIN, 1)),
                ((-1, i64::MIN + 1), (1, i64::MAX)),
            ];
            for (input, expected) in cases {
                let exp = Exp::new(input.0, input.1).unwrap();
                let expected_exp = Exp {
                    num: expected.0,
                    den: expected.1,
                };
                assert_eq!(exp, expected_exp, "Exp::new({input:?}) failed.");
            }
        }

        #[test]
        fn err_on_zero_denominator() {
            assert!(errors_match(
                &Exp::new(1, 0).unwrap_err(),
                &DimensionError::ZeroDenominator
            ));
        }

        #[test]
        fn err_on_exponent_overflow() {
            let cases = [(i64::MIN, -1), (1, i64::MIN)];
            for case in cases {
                assert!(errors_match(
                    &Exp::new(case.0, case.1).unwrap_err(),
                    &DimensionError::ExponentOverflow
                ));
            }
        }
    }

    mod int {
        use super::*;

        #[test]
        fn basic() {
            assert_eq!(Exp::int(3), Exp { num: 3, den: 1 });
        }

        #[test]
        fn err_on_exponent_overflow() {
            assert!(errors_match(
                &Exp::int(i64::MIN).try_neg().unwrap_err(),
                &DimensionError::ExponentOverflow
            ));
        }
    }

    mod from_i64 {
        use super::*;

        #[test]
        fn matches_int() {
            for n in [0, 3, -4, i64::MAX, i64::MIN] {
                assert_eq!(Exp::from(n), Exp::int(n));
            }
        }
    }

    #[test]
    fn is_zero() {
        assert!(Exp::ZERO.is_zero());
        assert!(!Exp::ONE.is_zero());
        assert!(Exp::new(0, 5).unwrap().is_zero());
    }

    #[test]
    fn is_one() {
        assert!(Exp::ONE.is_one());
        assert!(!Exp::ZERO.is_one());
        assert!(Exp::new(4, 4).unwrap().is_one());
    }

    #[test]
    fn is_int() {
        assert!(Exp::ONE.is_int());
        assert!(Exp::ZERO.is_int());
        assert!(Exp::int(4).is_int());
        assert!(Exp::new(6, 2).unwrap().is_int());
        assert!(!Exp::new(6, 4).unwrap().is_int());
    }

    #[test]
    fn to_f64() {
        assert_eq!(Exp::int(3).to_f64(), 3.0);
        assert_eq!(Exp::new(1, 2).unwrap().to_f64(), 0.5);
        assert_eq!(Exp::new(-3, 4).unwrap().to_f64(), -0.75);
    }

    mod try_mul {
        use super::*;

        #[test]
        fn basic() {
            let cases = [
                ((0, 1), (5, 3), (0, 1)),
                ((1, 2), (1, 1), (1, 2)),
                ((1, 2), (1, 2), (1, 4)),
                ((1, 1), (1, 2), (1, 2)),
                ((4, 3), (3, 2), (2, 1)),
                ((4, 7), (-1, 3), (-4, 21)),
                ((-1, 4), (3, 4), (-3, 16)),
                ((-7, 3), (-7, 3), (49, 9)),
                ((i64::MAX, 2), (2, i64::MAX), (1, 1)),
                ((i64::MIN + 1, 3), (-3, i64::MAX), (1, 1)),
                ((i64::MIN / 2, 1), (2, 1), (i64::MIN, 1)),
            ];
            for (lhs, rhs, expected) in cases {
                let lhs_exp = Exp {
                    num: lhs.0,
                    den: lhs.1,
                };
                let rhs_exp = Exp {
                    num: rhs.0,
                    den: rhs.1,
                };
                let expected_exp = Exp {
                    num: expected.0,
                    den: expected.1,
                };
                assert_eq!(lhs_exp.try_mul(rhs_exp).unwrap(), expected_exp);
            }
        }

        #[test]
        fn err_on_exponent_overflow() {
            let cases = [
                ((i64::MAX, 1), (2, 1)),
                ((i64::MIN + 1, 1), (2, 1)),
                (((i64::MAX - 1) / 2 + 1, 1), (2, 1)),
                ((i64::MIN / 2 - 1, 1), (2, 1)),
                ((1, i64::MAX), (1, 2)),
                ((1, i64::MIN + 1), (1, 2)),
                ((1, (i64::MAX - 1) / 2 + 1), (1, 2)),
                ((1, i64::MIN / 2), (1, 2)),
            ];
            for (lhs, rhs) in cases {
                let lhs_exp = Exp {
                    num: lhs.0,
                    den: lhs.1,
                };
                let rhs_exp = Exp {
                    num: rhs.0,
                    den: rhs.1,
                };
                assert!(errors_match(
                    &lhs_exp.try_mul(rhs_exp).unwrap_err(),
                    &DimensionError::ExponentOverflow
                ));
            }
        }
    }

    mod try_add {
        use super::*;

        #[test]
        fn basic() {
            let cases = [
                ((0, 1), (5, 3), (5, 3)),
                ((1, 2), (1, 1), (3, 2)),
                ((1, 2), (1, 2), (1, 1)),
                ((1, 1), (1, 2), (3, 2)),
                ((4, 3), (3, 2), (17, 6)),
                ((4, 7), (-1, 3), (5, 21)),
                ((-4, 7), (1, 3), (-5, 21)),
                ((-1, 4), (3, 4), (1, 2)),
                ((-7, 3), (7, 3), (0, 1)),
                ((i64::MAX - 1, i64::MAX), (1, i64::MAX), (1, 1)),
                (
                    (1, i64::MAX - 1),
                    (1, i64::MAX - 1),
                    (1, (i64::MAX - 1) / 2),
                ),
            ];
            for (lhs, rhs, expected) in cases {
                let lhs_exp = Exp {
                    num: lhs.0,
                    den: lhs.1,
                };
                let rhs_exp = Exp {
                    num: rhs.0,
                    den: rhs.1,
                };
                let expected_exp = Exp {
                    num: expected.0,
                    den: expected.1,
                };
                assert_eq!(lhs_exp.try_add(rhs_exp).unwrap(), expected_exp);
            }
        }

        #[test]
        fn err_on_exponent_overflow() {
            let cases = [
                ((i64::MAX, 1), (1, 1)),
                ((i64::MIN, 1), (-1, 1)),
                ((1, i64::MAX), (1, 1)),
                ((1, i64::MIN), (-1, 1)),
            ];
            for (lhs, rhs) in cases {
                let lhs_exp = Exp {
                    num: lhs.0,
                    den: lhs.1,
                };
                let rhs_exp = Exp {
                    num: rhs.0,
                    den: rhs.1,
                };
                assert!(errors_match(
                    &lhs_exp.try_add(rhs_exp).unwrap_err(),
                    &DimensionError::ExponentOverflow
                ));
            }
        }
    }

    mod try_neg {
        use super::*;

        #[test]
        fn basic() {
            let exp = Exp::new(2, 3).unwrap();
            assert_eq!(exp.try_neg().unwrap(), Exp { num: -2, den: 3 });
        }

        #[test]
        fn err_on_exponent_overflow() {
            let exp = Exp {
                num: i64::MIN,
                den: 1,
            };
            assert!(errors_match(
                &exp.try_neg().unwrap_err(),
                &DimensionError::ExponentOverflow
            ));
        }
    }

    mod try_sub {
        use super::*;
        use crate::test_utils::errors_match;

        #[test]
        fn basic() {
            let exp = Exp::new(2, 3).unwrap();
            assert_eq!(exp.try_sub(exp).unwrap(), Exp::ZERO);
        }

        #[test]
        fn propagates_exponent_overflow_error() {
            let exp = Exp::int((i64::MAX - 1) / 2 + 1);
            let err = exp.try_sub(exp.try_neg().unwrap()).unwrap_err();
            let expected_err = DimensionError::ExponentOverflow;
            assert!(errors_match(&err, &expected_err));
        }
    }

    mod try_recip {
        use super::*;
        use crate::test_utils::errors_match;

        #[test]
        fn basic() {
            let exp = Exp { num: -1, den: 2 };
            assert_eq!(exp.try_recip().unwrap(), Exp { num: -2, den: 1 });
        }

        #[test]
        fn propagates_zero_denominator_error() {
            let exp = Exp { num: 0, den: 1 };
            let err = exp.try_recip().unwrap_err();
            let expected_err = DimensionError::ZeroDenominator;
            assert!(errors_match(&err, &expected_err))
        }

        #[test]
        fn propagates_exponent_overflow_error() {
            let err = Exp::int(i64::MIN).try_recip().unwrap_err();
            let expected_err = DimensionError::ExponentOverflow;
            assert!(errors_match(&err, &expected_err));
        }
    }

    mod ops {
        use super::*;

        #[test]
        fn operators_match_try_methods() {
            let a = Exp::new(1, 2).unwrap();
            let b = Exp::new(2, 3).unwrap();
            assert_eq!(a + b, a.try_add(b).unwrap());
            assert_eq!(a - b, a.try_sub(b).unwrap());
            assert_eq!(a * b, a.try_mul(b).unwrap());
            assert_eq!(-a, a.try_neg().unwrap());
        }

        #[test]
        #[should_panic(expected = "exponent arithmetic overflow")]
        fn add_panics_on_overflow() {
            let _ = Exp::int(i64::MAX) + Exp::int(1);
        }

        #[test]
        #[should_panic(expected = "exponent arithmetic overflow")]
        fn sub_panics_on_overflow() {
            let _ = Exp::int(i64::MIN) - Exp::int(1);
        }

        #[test]
        #[should_panic(expected = "exponent arithmetic overflow")]
        fn mul_panics_on_overflow() {
            let _ = Exp::int(i64::MAX) * Exp::int(2);
        }

        #[test]
        #[should_panic(expected = "exponent arithmetic overflow")]
        fn neg_panics_on_overflow() {
            let _ = -Exp::int(i64::MIN);
        }
    }

    mod panic_location {
        use super::*;
        use crate::test_utils::assert_panics_at_this_line;

        #[test]
        fn operators_panic_at_the_callers_line() {
            let (max, min) = (Exp::int(i64::MAX), Exp::int(i64::MIN));
            assert_panics_at_this_line!(max + Exp::int(1));
            assert_panics_at_this_line!(min - Exp::int(1));
            assert_panics_at_this_line!(max * Exp::int(2));
            assert_panics_at_this_line!(-min);
        }
    }
}
