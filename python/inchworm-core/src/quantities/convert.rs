//! [`convert`]: the one place where a Python magnitude is converted between units.

use inchworm_units::Converter;
use pyo3::prelude::*;

/// Returns `value` converted by `converter`, with Python's operators: `value * factor + offset`.
///
/// An identity conversion leaves the value as it is: multiplying by `1.0` would turn a `Fraction`
/// into a float and copy an array.
pub(super) fn convert<'py>(
    value: Bound<'py, PyAny>,
    converter: Converter,
) -> PyResult<Bound<'py, PyAny>> {
    // An identity conversion leaves the value as it is: multiplying by `1.0` would turn
    // a `Fraction` into a float and copy an array.
    if converter.factor() == 1.0 && converter.is_linear() {
        return Ok(value);
    }
    let scaled = value.mul(converter.factor())?;
    if converter.is_linear() {
        Ok(scaled)
    } else {
        scaled.add(converter.offset())
    }
}
