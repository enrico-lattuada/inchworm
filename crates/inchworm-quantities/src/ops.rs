//! Operators for quantities and scale values: each delegates to a `try_` method of
//! [`Quantity`] or [`ScaleValue`] and panics with its error message.

use crate::{Magnitude, Quantity, ScaleValue, error::unwrap_or_panic};
use inchworm_units::DeltaUnit;

/// Implements `$trait` for the four owned/borrowed combinations of a `$lhs` and a `$rhs`
/// operand, with a `$output` as the result, delegating to `$lhs::$try_method` and panicking
/// with its error message.
macro_rules! impl_binary_op {
    ($trait:ident, $method:ident, $lhs:ident, $rhs:ident, $output:ident, $try_method:ident, $($bounds:tt)+) => {
        #[doc = concat!("Delegates to [`", stringify!($lhs), "::", stringify!($try_method), "`].")]
        ///
        /// # Panics
        ///
        /// Panics with the error message in the cases where that method returns an error.
        impl<M: $($bounds)+> std::ops::$trait<&$rhs<M>> for &$lhs<M> {
            type Output = $output<M>;
            #[track_caller]
            fn $method(self, rhs: &$rhs<M>) -> Self::Output {
                unwrap_or_panic(self.$try_method(rhs))
            }
        }

        /// Delegates to the impl for two borrowed operands; panics under the same conditions.
        impl<M: $($bounds)+> std::ops::$trait<$rhs<M>> for $lhs<M> {
            type Output = $output<M>;
            #[track_caller]
            fn $method(self, rhs: $rhs<M>) -> Self::Output {
                std::ops::$trait::$method(&self, &rhs)
            }
        }

        /// Delegates to the impl for two borrowed operands; panics under the same conditions.
        impl<M: $($bounds)+> std::ops::$trait<&$rhs<M>> for $lhs<M> {
            type Output = $output<M>;
            #[track_caller]
            fn $method(self, rhs: &$rhs<M>) -> Self::Output {
                std::ops::$trait::$method(&self, rhs)
            }
        }

        /// Delegates to the impl for two borrowed operands; panics under the same conditions.
        impl<M: $($bounds)+> std::ops::$trait<$rhs<M>> for &$lhs<M> {
            type Output = $output<M>;
            #[track_caller]
            fn $method(self, rhs: $rhs<M>) -> Self::Output {
                std::ops::$trait::$method(self, &rhs)
            }
        }
    };
}

macro_rules! impl_unit_op {
    ($trait:ident, $method:ident, $try_method:ident) => {
        #[doc = concat!("Delegates to [`Quantity::", stringify!($try_method), "`].")]
        ///
        /// # Panics
        ///
        /// Panics with the error message if the quantity is a reading in a point unit, or the
        /// units cannot be combined.
        impl<M: Clone> std::ops::$trait<&DeltaUnit> for &Quantity<M> {
            type Output = Quantity<M>;
            #[track_caller]
            fn $method(self, rhs: &DeltaUnit) -> Self::Output {
                unwrap_or_panic(self.$try_method(rhs))
            }
        }

        /// Delegates to the impl for a borrowed quantity and unit; panics under the same conditions.
        impl<M: Clone> std::ops::$trait<&DeltaUnit> for Quantity<M> {
            type Output = Quantity<M>;
            #[track_caller]
            fn $method(self, rhs: &DeltaUnit) -> Self::Output {
                std::ops::$trait::$method(&self, rhs)
            }
        }

        /// Delegates to the impl for a borrowed quantity and unit; panics under the same conditions.
        impl<M: Clone> std::ops::$trait<DeltaUnit> for &Quantity<M> {
            type Output = Quantity<M>;
            #[track_caller]
            fn $method(self, rhs: DeltaUnit) -> Self::Output {
                std::ops::$trait::$method(self, &rhs)
            }
        }

        /// Delegates to the impl for a borrowed quantity and unit; panics under the same conditions.
        impl<M: Clone> std::ops::$trait<DeltaUnit> for Quantity<M> {
            type Output = Quantity<M>;
            #[track_caller]
            fn $method(self, rhs: DeltaUnit) -> Self::Output {
                std::ops::$trait::$method(&self, &rhs)
            }
        }
    };
}

// A quantity and a quantity.
impl_binary_op!(
    Add,
    add,
    Quantity,
    Quantity,
    Quantity,
    try_add,
    Magnitude<Output = M> + std::ops::Add<Output = M> + Clone
);
impl_binary_op!(
    Sub,
    sub,
    Quantity,
    Quantity,
    Quantity,
    try_sub,
    Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone
);
impl_binary_op!(
    Mul,
    mul,
    Quantity,
    Quantity,
    Quantity,
    try_mul,
    std::ops::Mul<Output = M> + Clone
);
impl_binary_op!(
    Div,
    div,
    Quantity,
    Quantity,
    Quantity,
    try_div,
    std::ops::Div<Output = M> + Clone
);

// A scale value and a quantity, then two scale values.
impl_binary_op!(
    Add,
    add,
    ScaleValue,
    Quantity,
    ScaleValue,
    try_add,
    Magnitude<Output = M> + std::ops::Add<Output = M> + Clone
);
impl_binary_op!(
    Sub,
    sub,
    ScaleValue,
    Quantity,
    ScaleValue,
    try_sub,
    Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone
);
impl_binary_op!(
    Sub,
    sub,
    ScaleValue,
    ScaleValue,
    Quantity,
    try_difference,
    Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone
);

impl_unit_op!(Mul, mul, try_mul_unit);
impl_unit_op!(Div, div, try_div_unit);

/// `quantity + value`: the value shifted by the quantity, on the value's scale, as
/// `value + quantity`. Delegates to [`ScaleValue::try_add`].
///
/// # Panics
///
/// Panics with the error message in the cases where that method returns an error.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::Add<&ScaleValue<M>>
    for &Quantity<M>
{
    type Output = ScaleValue<M>;

    #[track_caller]
    fn add(self, rhs: &ScaleValue<M>) -> Self::Output {
        unwrap_or_panic(rhs.try_add(self))
    }
}

/// Delegates to the impl for a borrowed quantity and value; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::Add<ScaleValue<M>>
    for Quantity<M>
{
    type Output = ScaleValue<M>;

    #[track_caller]
    fn add(self, rhs: ScaleValue<M>) -> Self::Output {
        std::ops::Add::add(&self, &rhs)
    }
}

/// Delegates to the impl for a borrowed quantity and value; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::Add<&ScaleValue<M>>
    for Quantity<M>
{
    type Output = ScaleValue<M>;

    #[track_caller]
    fn add(self, rhs: &ScaleValue<M>) -> Self::Output {
        std::ops::Add::add(&self, rhs)
    }
}

/// Delegates to the impl for a borrowed quantity and value; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::Add<ScaleValue<M>>
    for &Quantity<M>
{
    type Output = ScaleValue<M>;

    #[track_caller]
    fn add(self, rhs: ScaleValue<M>) -> Self::Output {
        std::ops::Add::add(self, &rhs)
    }
}

/// `self += rhs`: adds `rhs`, converted to the scale's unit, in place. The value stays on its
/// scale. Delegates to [`ScaleValue::try_add`].
///
/// # Panics
///
/// Panics with the error message in the cases where that method returns an error.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::AddAssign<Quantity<M>>
    for ScaleValue<M>
{
    #[track_caller]
    fn add_assign(&mut self, rhs: Quantity<M>) {
        *self = unwrap_or_panic(self.try_add(&rhs));
    }
}

/// As `self += rhs` with an owned `rhs`, without consuming it. Delegates to
/// [`ScaleValue::try_add`]; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::AddAssign<&Quantity<M>>
    for ScaleValue<M>
{
    #[track_caller]
    fn add_assign(&mut self, rhs: &Quantity<M>) {
        *self = unwrap_or_panic(self.try_add(rhs));
    }
}

/// `self -= rhs`: subtracts `rhs`, converted to the scale's unit, in place. The value stays on
/// its scale. Delegates to [`ScaleValue::try_sub`].
///
/// # Panics
///
/// Panics with the error message in the cases where that method returns an error.
impl<M: Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone> std::ops::SubAssign<Quantity<M>>
    for ScaleValue<M>
{
    #[track_caller]
    fn sub_assign(&mut self, rhs: Quantity<M>) {
        *self = unwrap_or_panic(self.try_sub(&rhs));
    }
}

/// As `self -= rhs` with an owned `rhs`, without consuming it. Delegates to
/// [`ScaleValue::try_sub`]; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone> std::ops::SubAssign<&Quantity<M>>
    for ScaleValue<M>
{
    #[track_caller]
    fn sub_assign(&mut self, rhs: &Quantity<M>) {
        *self = unwrap_or_panic(self.try_sub(rhs));
    }
}

/// `self += rhs`: adds `rhs`, converted to `self`'s unit, in place. Delegates to
/// [`Quantity::try_add`].
///
/// # Panics
///
/// Panics with the error message if `rhs` cannot be converted to `self`'s unit (incompatible
/// dimensions, or partially compatible ones the effective policy does not permit), or if both
/// quantities are readings.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::AddAssign
    for Quantity<M>
{
    #[track_caller]
    fn add_assign(&mut self, rhs: Self) {
        *self = unwrap_or_panic(self.try_add(&rhs));
    }
}

/// As `self += rhs` with an owned `rhs`, without consuming it. Delegates to
/// [`Quantity::try_add`]; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Add<Output = M> + Clone> std::ops::AddAssign<&Quantity<M>>
    for Quantity<M>
{
    #[track_caller]
    fn add_assign(&mut self, rhs: &Quantity<M>) {
        *self = unwrap_or_panic(self.try_add(rhs));
    }
}

/// `self -= rhs`: subtracts `rhs`, converted to `self`'s unit, in place. Delegates to
/// [`Quantity::try_sub`].
///
/// # Panics
///
/// Panics with the error message if `rhs` cannot be converted to `self`'s unit (incompatible
/// dimensions, or partially compatible ones the effective policy does not permit), or if
/// `self` is a difference and `rhs` a reading.
impl<M: Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone> std::ops::SubAssign
    for Quantity<M>
{
    #[track_caller]
    fn sub_assign(&mut self, rhs: Self) {
        *self = unwrap_or_panic(self.try_sub(&rhs));
    }
}

/// As `self -= rhs` with an owned `rhs`, without consuming it. Delegates to
/// [`Quantity::try_sub`]; panics under the same conditions.
impl<M: Magnitude<Output = M> + std::ops::Sub<Output = M> + Clone> std::ops::SubAssign<&Quantity<M>>
    for Quantity<M>
{
    #[track_caller]
    fn sub_assign(&mut self, rhs: &Self) {
        *self = unwrap_or_panic(self.try_sub(rhs));
    }
}

/// Delegates to [`Quantity::try_mul_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Mul<f64, Output = M> + Clone> std::ops::Mul<f64> for Quantity<M> {
    type Output = Quantity<M>;
    #[track_caller]
    fn mul(self, rhs: f64) -> Self::Output {
        unwrap_or_panic(self.try_mul_scalar(rhs))
    }
}

/// Delegates to [`Quantity::try_mul_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Mul<f64, Output = M> + Clone> std::ops::Mul<f64> for &Quantity<M> {
    type Output = Quantity<M>;
    #[track_caller]
    fn mul(self, rhs: f64) -> Self::Output {
        unwrap_or_panic(self.try_mul_scalar(rhs))
    }
}

/// Delegates to [`Quantity::try_mul_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Mul<f64, Output = M> + Clone> std::ops::MulAssign<f64> for Quantity<M> {
    #[track_caller]
    fn mul_assign(&mut self, rhs: f64) {
        *self = unwrap_or_panic(self.try_mul_scalar(rhs));
    }
}

/// `self / rhs`: the scalar divided by the quantity, inverting the unit (`3 / 2 s` is
/// `1.5 1/s`). Delegates to [`Quantity::try_scalar_div`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: Clone> std::ops::Div<Quantity<M>> for f64
where
    f64: std::ops::Div<M, Output = M>,
{
    type Output = Quantity<M>;
    #[track_caller]
    fn div(self, rhs: Quantity<M>) -> Self::Output {
        unwrap_or_panic(rhs.try_scalar_div(self))
    }
}

/// `self / rhs`: the scalar divided by the quantity, inverting the unit (`3 / 2 s` is
/// `1.5 1/s`). Delegates to [`Quantity::try_scalar_div`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: Clone> std::ops::Div<&Quantity<M>> for f64
where
    f64: std::ops::Div<M, Output = M>,
{
    type Output = Quantity<M>;
    #[track_caller]
    fn div(self, rhs: &Quantity<M>) -> Self::Output {
        unwrap_or_panic(rhs.try_scalar_div(self))
    }
}

/// Delegates to [`Quantity::try_mul_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Mul<f64, Output = M> + Clone> std::ops::Mul<Quantity<M>> for f64 {
    type Output = Quantity<M>;
    #[track_caller]
    fn mul(self, rhs: Quantity<M>) -> Self::Output {
        unwrap_or_panic(rhs.try_mul_scalar(self))
    }
}

/// Delegates to [`Quantity::try_mul_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Mul<f64, Output = M> + Clone> std::ops::Mul<&Quantity<M>> for f64 {
    type Output = Quantity<M>;
    #[track_caller]
    fn mul(self, rhs: &Quantity<M>) -> Self::Output {
        unwrap_or_panic(rhs.try_mul_scalar(self))
    }
}

/// Delegates to [`Quantity::try_div_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Div<f64, Output = M> + Clone> std::ops::Div<f64> for Quantity<M> {
    type Output = Quantity<M>;
    #[track_caller]
    fn div(self, rhs: f64) -> Self::Output {
        unwrap_or_panic(self.try_div_scalar(rhs))
    }
}

/// Delegates to [`Quantity::try_div_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Div<f64, Output = M> + Clone> std::ops::Div<f64> for &Quantity<M> {
    type Output = Quantity<M>;
    #[track_caller]
    fn div(self, rhs: f64) -> Self::Output {
        unwrap_or_panic(self.try_div_scalar(rhs))
    }
}

/// Delegates to [`Quantity::try_div_scalar`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Div<f64, Output = M> + Clone> std::ops::DivAssign<f64> for Quantity<M> {
    #[track_caller]
    fn div_assign(&mut self, rhs: f64) {
        *self = unwrap_or_panic(self.try_div_scalar(rhs));
    }
}

/// Delegates to [`Quantity::try_neg`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Neg<Output = M> + Clone> std::ops::Neg for &Quantity<M> {
    type Output = Quantity<M>;
    #[track_caller]
    fn neg(self) -> Self::Output {
        unwrap_or_panic(self.try_neg())
    }
}

/// Delegates to [`Quantity::try_neg`].
///
/// # Panics
///
/// Panics with the error message if the quantity is a reading in a point unit.
impl<M: std::ops::Neg<Output = M> + Clone> std::ops::Neg for Quantity<M> {
    type Output = Quantity<M>;
    #[track_caller]
    fn neg(self) -> Self::Output {
        unwrap_or_panic(self.try_neg())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{assert_close, scale, scales_registry, test_registry, unit};

    #[test]
    fn add_matches_try_method() {
        let ureg = test_registry();
        let a = Quantity::new(2.0, unit(&ureg, "m"));
        let b = Quantity::new(3.0, unit(&ureg, "m"));
        let sum = a.try_add(&b).unwrap();
        let sum_op = &a + &b;
        assert_close(*sum.magnitude(), *sum_op.magnitude());
        assert_eq!(sum.unit(), sum_op.unit());
    }

    #[test]
    fn sub_matches_try_method() {
        let ureg = test_registry();
        let a = Quantity::new(2.0, unit(&ureg, "m"));
        let b = Quantity::new(3.0, unit(&ureg, "m"));
        let diff = a.try_sub(&b).unwrap();
        let diff_op = &a - &b;
        assert_close(*diff.magnitude(), *diff_op.magnitude());
        assert_eq!(diff.unit(), diff_op.unit());
    }

    #[test]
    fn mul_matches_try_method() {
        let ureg = test_registry();
        let a = Quantity::new(2.0, unit(&ureg, "m"));
        let b = Quantity::new(3.0, unit(&ureg, "m"));
        let prod = a.try_mul(&b).unwrap();
        let prod_op = &a * &b;
        assert_close(*prod.magnitude(), *prod_op.magnitude());
        assert_eq!(prod.unit(), prod_op.unit());
    }

    #[test]
    fn div_matches_try_method() {
        let ureg = test_registry();
        let a = Quantity::new(2.0, unit(&ureg, "m"));
        let b = Quantity::new(3.0, unit(&ureg, "m"));
        let ratio = a.try_div(&b).unwrap();
        let ratio_op = &a / &b;
        assert_close(*ratio.magnitude(), *ratio_op.magnitude());
        assert_eq!(ratio.unit(), ratio_op.unit());
    }

    #[test]
    fn accepts_owned_and_borrowed_operands() {
        let ureg = test_registry();
        let a = Quantity::new(2.0, unit(&ureg, "m"));
        let b = Quantity::new(3.0, unit(&ureg, "m"));
        let expected = &a + &b;
        for sum in [a.clone() + b.clone(), a.clone() + &b, &a + b.clone()] {
            assert_close(*sum.magnitude(), *expected.magnitude());
            assert_eq!(sum.unit(), expected.unit());
        }
    }

    #[test]
    fn scales_on_either_side() {
        let ureg = test_registry();
        let meter = unit(&ureg, "m");
        let q = Quantity::new(2.0, meter.clone());
        let cases = [
            (&q * 3.0, 6.0),
            (3.0 * &q, 6.0),
            (q.clone() * 3.0, 6.0),
            (3.0 * q.clone(), 6.0),
            (&q / 2.0, 1.0),
            (q.clone() / 2.0, 1.0),
        ];
        for (scaled, expected) in cases {
            assert_close(*scaled.magnitude(), expected);
            assert_eq!(scaled.unit(), &meter);
        }
    }

    #[test]
    #[should_panic(expected = "cannot add two readings")]
    fn panics_with_the_error_message() {
        let ureg = test_registry();
        let reading = Quantity::new(20.0, unit(&ureg, "degC"));
        let _ = &reading + &reading;
    }

    #[test]
    #[should_panic(expected = "cannot scale a reading")]
    fn scaling_a_reading_panics() {
        let ureg = test_registry();
        let reading = Quantity::new(20.0, unit(&ureg, "degC"));
        let _ = 2.0 * &reading;
    }

    #[test]
    #[should_panic(expected = "cannot be multiplied, divided, or raised to a power")]
    fn dividing_by_a_reading_panics() {
        let ureg = test_registry();
        let reading = Quantity::new(20.0, unit(&ureg, "degC"));
        let _ = 1.0 / &reading;
    }

    #[test]
    fn negates_a_difference() {
        let ureg = test_registry();
        let negated = -&Quantity::new(3.0, unit(&ureg, "m"));
        assert_close(*negated.magnitude(), -3.0);
        assert_eq!(negated.unit(), &unit(&ureg, "m"));
    }

    #[test]
    fn divides_a_scalar_by_a_quantity() {
        let ureg = test_registry();
        let quantity = Quantity::new(2.0, unit(&ureg, "s"));
        let ratio = 3.0 / &quantity;
        assert_close(*ratio.magnitude(), 1.5);
        assert_eq!(ratio.unit(), &unit(&ureg, "1/s"));
    }

    mod assign {
        use super::*;

        #[test]
        fn add_assign_matches_add() {
            let ureg = test_registry();
            let b = Quantity::new(500.0, unit(&ureg, "m"));
            let mut owned = Quantity::new(1.0, unit(&ureg, "km"));
            let mut borrowed = owned.clone();
            let expected = &owned + &b;
            owned += b.clone();
            borrowed += &b;
            for sum in [owned, borrowed] {
                assert_close(*sum.magnitude(), *expected.magnitude());
                assert_eq!(sum.unit(), expected.unit());
            }
        }

        #[test]
        fn sub_assign_matches_sub() {
            let ureg = test_registry();
            let b = Quantity::new(500.0, unit(&ureg, "m"));
            let mut owned = Quantity::new(1.0, unit(&ureg, "km"));
            let mut borrowed = owned.clone();
            let expected = &owned - &b;
            owned -= b.clone();
            borrowed -= &b;
            for difference in [owned, borrowed] {
                assert_close(*difference.magnitude(), *expected.magnitude());
                assert_eq!(difference.unit(), expected.unit());
            }
        }

        #[test]
        fn scales_in_place() {
            let ureg = test_registry();
            let mut q = Quantity::new(2.0, unit(&ureg, "m"));
            q *= 3.0;
            assert_close(*q.magnitude(), 6.0);
            q /= 4.0;
            assert_close(*q.magnitude(), 1.5);
            assert_eq!(q.unit(), &unit(&ureg, "m"));
        }

        #[test]
        fn adding_a_difference_to_a_reading_keeps_a_reading() {
            let ureg = test_registry();
            let mut reading = Quantity::new(20.0, unit(&ureg, "degC"));
            reading += Quantity::new(9.0, unit(&ureg, "delta_degF"));
            assert_close(*reading.magnitude(), 25.0);
            assert_eq!(reading.unit(), &unit(&ureg, "degC"));
        }

        #[test]
        #[should_panic(expected = "cannot add two readings")]
        fn adding_two_readings_panics() {
            let ureg = test_registry();
            let mut reading = Quantity::new(20.0, unit(&ureg, "degC"));
            reading += Quantity::new(10.0, unit(&ureg, "degC"));
        }

        #[test]
        #[should_panic(expected = "cannot scale a reading")]
        fn scaling_a_reading_panics() {
            let ureg = test_registry();
            let mut reading = Quantity::new(20.0, unit(&ureg, "degC"));
            reading *= 2.0;
        }
    }

    mod unit_operators {
        use super::*;
        use inchworm_units::Unit;

        fn delta(ureg: &inchworm_units::UnitRegistry, expr: &str) -> DeltaUnit {
            let Unit::Delta(delta) = unit(ureg, expr) else {
                panic!("{expr} is not a delta unit")
            };
            delta
        }

        #[test]
        fn multiply_and_divide_the_unit() {
            let ureg = test_registry();
            let q = Quantity::new(2.0, unit(&ureg, "m"));
            let s = delta(&ureg, "s");
            let cases = [
                (&q * &s, "m s"),
                (q.clone() * s.clone(), "m s"),
                (&q / &s, "m/s"),
                (q.clone() / s.clone(), "m/s"),
            ];
            for (result, expected) in cases {
                assert_close(*result.magnitude(), 2.0);
                assert_eq!(result.unit(), &unit(&ureg, expected));
            }
        }

        #[test]
        #[should_panic(expected = "cannot be multiplied, divided, or raised to a power")]
        fn multiplying_a_reading_panics() {
            let ureg = test_registry();
            let reading = Quantity::new(20.0, unit(&ureg, "degC"));
            let _ = &reading * &delta(&ureg, "s");
        }
    }

    mod scale_value {
        use super::*;

        #[test]
        fn add_matches_try_method() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let sum = value.try_add(&height).unwrap();
            let sum_op = &value + &height;
            assert_close(*sum_op.magnitude(), *sum.magnitude());
            assert_eq!(sum_op.scale(), sum.scale());
        }

        #[test]
        fn sub_matches_try_method() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let lower = value.try_sub(&height).unwrap();
            let lower_op = &value - &height;
            assert_close(*lower_op.magnitude(), *lower.magnitude());
            assert_eq!(lower_op.scale(), lower.scale());
        }

        #[test]
        fn sub_of_two_values_matches_try_difference() {
            let ureg = scales_registry();
            let top = ScaleValue::new(554.8, scale(&ureg, "alt"));
            let bottom = ScaleValue::new(0.0, scale(&ureg, "aal"));
            let difference = top.try_difference(&bottom).unwrap();
            let difference_op = &top - &bottom;
            assert_close(*difference_op.magnitude(), *difference.magnitude());
            assert_eq!(difference_op.unit(), difference.unit());
        }

        #[test]
        fn a_quantity_plus_a_value_is_the_value_plus_the_quantity() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let expected = &value + &height;
            let sums = [
                &height + &value,
                height.clone() + value.clone(),
                height.clone() + &value,
                &height + value.clone(),
            ];
            for sum in sums {
                assert_close(*sum.magnitude(), *expected.magnitude());
                assert_eq!(sum.scale(), expected.scale());
            }
        }

        #[test]
        fn accepts_owned_and_borrowed_operands() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let expected = &value + &height;
            let sums = [
                value.clone() + height.clone(),
                value.clone() + &height,
                &value + height.clone(),
            ];
            for sum in sums {
                assert_close(*sum.magnitude(), *expected.magnitude());
                assert_eq!(sum.scale(), expected.scale());
            }

            let other = ScaleValue::new(554.8, scale(&ureg, "alt"));
            let expected = &value - &other;
            let differences = [
                value.clone() - other.clone(),
                value.clone() - &other,
                &value - other.clone(),
            ];
            for difference in differences {
                assert_close(*difference.magnitude(), *expected.magnitude());
                assert_eq!(difference.unit(), expected.unit());
            }
        }

        #[test]
        #[should_panic(expected = "cannot take a reading (`degC`) here")]
        fn adding_a_reading_panics_with_the_error_message() {
            let ureg = scales_registry();
            let value = ScaleValue::new(1000.0, scale(&ureg, "alt"));
            let _ = &value + &Quantity::new(20.0, unit(&ureg, "degC"));
        }

        #[test]
        #[should_panic(expected = "cannot relate scales `pos` and `alt`")]
        fn subtracting_unrelated_values_panics_with_the_error_message() {
            let ureg = scales_registry();
            let altitude = ScaleValue::new(1000.0, scale(&ureg, "alt"));
            let position = ScaleValue::new(1000.0, scale(&ureg, "pos"));
            let _ = &altitude - &position;
        }

        #[test]
        fn add_assign_matches_add() {
            let ureg = scales_registry();
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let mut owned = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            let mut borrowed = owned.clone();
            let expected = &owned + &height;
            owned += height.clone();
            borrowed += &height;
            for sum in [owned, borrowed] {
                assert_close(*sum.magnitude(), *expected.magnitude());
                assert_eq!(sum.scale(), expected.scale());
            }
        }

        #[test]
        fn sub_assign_matches_sub() {
            let ureg = scales_registry();
            let height = Quantity::new(304.8, unit(&ureg, "m"));
            let mut owned = ScaleValue::new(1000.0, scale(&ureg, "aal"));
            let mut borrowed = owned.clone();
            let expected = &owned - &height;
            owned -= height.clone();
            borrowed -= &height;
            for lower in [owned, borrowed] {
                assert_close(*lower.magnitude(), *expected.magnitude());
                assert_eq!(lower.scale(), expected.scale());
            }
        }

        #[test]
        #[should_panic(expected = "cannot take a reading (`degC`) here")]
        fn add_assigning_a_reading_panics_with_the_error_message() {
            let ureg = scales_registry();
            let mut value = ScaleValue::new(1000.0, scale(&ureg, "alt"));
            value += Quantity::new(20.0, unit(&ureg, "degC"));
        }
    }

    mod panic_location {
        use super::*;
        use crate::test_utils::assert_panics_at_this_line;
        use inchworm_units::Unit;

        #[test]
        fn quantity_operators_panic_at_the_callers_line() {
            let ureg = test_registry();
            let (m, s) = (
                Quantity::new(1.0, unit(&ureg, "m")),
                Quantity::new(1.0, unit(&ureg, "s")),
            );
            let t = Quantity::new(20.0, unit(&ureg, "degC"));
            let Unit::Delta(second) = unit(&ureg, "s") else {
                panic!("s is not a delta unit")
            };
            assert_panics_at_this_line!(&m + &s);
            assert_panics_at_this_line!(m.clone() + s.clone());
            assert_panics_at_this_line!(m.clone() + &s);
            assert_panics_at_this_line!(&m + s.clone());
            assert_panics_at_this_line!(&m - &s);
            assert_panics_at_this_line!(&t * &m);
            assert_panics_at_this_line!(&t / &m);
            assert_panics_at_this_line!(&t * &second);
            assert_panics_at_this_line!(t.clone() * &second);
            assert_panics_at_this_line!(&t * second.clone());
            assert_panics_at_this_line!(t.clone() / second.clone());
            assert_panics_at_this_line!(&t * 2.0);
            assert_panics_at_this_line!(t.clone() * 2.0);
            assert_panics_at_this_line!(2.0 * &t);
            assert_panics_at_this_line!(2.0 * t.clone());
            assert_panics_at_this_line!(&t / 2.0);
            assert_panics_at_this_line!(t.clone() / 2.0);
            assert_panics_at_this_line!(2.0 / &t);
            assert_panics_at_this_line!(2.0 / t.clone());
            assert_panics_at_this_line!(-&t);
            assert_panics_at_this_line!(-t.clone());
        }

        #[test]
        fn quantity_assignments_panic_at_the_callers_line() {
            let ureg = test_registry();
            let s = Quantity::new(1.0, unit(&ureg, "s"));
            let mut m = Quantity::new(1.0, unit(&ureg, "m"));
            let mut t = Quantity::new(20.0, unit(&ureg, "degC"));
            assert_panics_at_this_line!(m += s.clone());
            assert_panics_at_this_line!(m += &s);
            assert_panics_at_this_line!(m -= s.clone());
            assert_panics_at_this_line!(m -= &s);
            assert_panics_at_this_line!(t *= 2.0);
            assert_panics_at_this_line!(t /= 2.0);
        }

        #[test]
        fn scale_value_operators_panic_at_the_callers_line() {
            let ureg = scales_registry();
            let s = Quantity::new(1.0, unit(&ureg, "s"));
            let mut alt = ScaleValue::new(1.0, scale(&ureg, "alt"));
            let pos = ScaleValue::new(1.0, scale(&ureg, "pos"));
            assert_panics_at_this_line!(&alt + &s);
            assert_panics_at_this_line!(alt.clone() + s.clone());
            assert_panics_at_this_line!(&alt - &s);
            assert_panics_at_this_line!(&alt - &pos);
            assert_panics_at_this_line!(alt.clone() - pos.clone());
            assert_panics_at_this_line!(&s + &alt);
            assert_panics_at_this_line!(s.clone() + alt.clone());
            assert_panics_at_this_line!(s.clone() + &alt);
            assert_panics_at_this_line!(&s + alt.clone());
            assert_panics_at_this_line!(alt += s.clone());
            assert_panics_at_this_line!(alt += &s);
            assert_panics_at_this_line!(alt -= s.clone());
            assert_panics_at_this_line!(alt -= &s);
        }
    }
}
