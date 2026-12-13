//! [`Lazy`]: a magnitude whose arithmetic the Rust quantity rules record and Python does.

use inchworm_quantities::Magnitude;
use inchworm_units::Converter;
use pyo3::prelude::*;

/// A magnitude for Python to compute. A Rust quantity operation run on `Lazy` magnitudes decides
/// the unit and every error, and records the arithmetic, which cannot fail;
/// [`eval`](Self::eval) then does it with Python's operators, which can (e.g., arrays of different
/// shapes).
#[derive(Clone, Debug)]
pub(super) enum Lazy {
    /// The left operand's magnitude.
    Left,
    /// The right operand's magnitude.
    Right,
    Number(f64),
    Convert(Box<Lazy>, Converter),
    Add(Box<Lazy>, Box<Lazy>),
    Sub(Box<Lazy>, Box<Lazy>),
    Mul(Box<Lazy>, Box<Lazy>),
    Div(Box<Lazy>, Box<Lazy>),
    Neg(Box<Lazy>),
}

impl std::ops::Add for Lazy {
    type Output = Lazy;

    fn add(self, rhs: Self) -> Self::Output {
        Self::Add(Box::new(self), Box::new(rhs))
    }
}

impl std::ops::Sub for Lazy {
    type Output = Lazy;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::Sub(Box::new(self), Box::new(rhs))
    }
}

impl std::ops::Mul for Lazy {
    type Output = Lazy;

    fn mul(self, rhs: Self) -> Self::Output {
        Self::Mul(Box::new(self), Box::new(rhs))
    }
}

impl std::ops::Div for Lazy {
    type Output = Lazy;

    fn div(self, rhs: Self) -> Self::Output {
        Self::Div(Box::new(self), Box::new(rhs))
    }
}

impl std::ops::Neg for Lazy {
    type Output = Lazy;

    fn neg(self) -> Self::Output {
        Self::Neg(Box::new(self))
    }
}

impl std::ops::Mul<f64> for Lazy {
    type Output = Lazy;

    fn mul(self, rhs: f64) -> Self::Output {
        self * Self::Number(rhs)
    }
}

impl std::ops::Div<f64> for Lazy {
    type Output = Lazy;

    fn div(self, rhs: f64) -> Self::Output {
        self / Self::Number(rhs)
    }
}

impl std::ops::Div<Lazy> for f64 {
    type Output = Lazy;

    fn div(self, rhs: Lazy) -> Self::Output {
        Lazy::Number(self) / rhs
    }
}

impl Magnitude for Lazy {
    type Output = Lazy;

    fn convert(&self, converter: Converter) -> Self::Output {
        Self::Convert(Box::new(self.clone()), converter)
    }
}

impl Lazy {
    /// The recorded arithmetic, done by Python on the operands' magnitudes.
    ///
    /// # Panics
    ///
    /// If it uses the right operand and `right` is `None`.
    pub(super) fn eval<'py>(
        &self,
        left: &Bound<'py, PyAny>,
        right: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let eval = |lazy: &Lazy| lazy.eval(left, right);
        match self {
            Self::Left => Ok(left.clone()),
            Self::Right => Ok(right.expect("a binary operation").clone()),
            Self::Number(n) => Ok(n.into_pyobject(left.py())?.into_any()),
            Self::Add(a, b) => eval(a)?.add(eval(b)?),
            Self::Sub(a, b) => eval(a)?.sub(eval(b)?),
            Self::Mul(a, b) => eval(a)?.mul(eval(b)?),
            Self::Div(a, b) => eval(a)?.div(eval(b)?),
            Self::Neg(a) => eval(a)?.neg(),
            // An identity conversion leaves the value as it is: multiplying by `1.0` would turn
            // a `Fraction` into a float and copy an array.
            Self::Convert(value, converter)
                if converter.factor() == 1.0 && converter.is_linear() =>
            {
                eval(value)
            }
            Self::Convert(value, converter) => {
                let scaled = eval(value)?.mul(converter.factor())?;
                if converter.is_linear() {
                    Ok(scaled)
                } else {
                    scaled.add(converter.offset())
                }
            }
        }
    }
}
