//! [`Signature`]: what a function asks of its arguments' units and what units its results have,
//! and the [`Plan`] that applies it to given units.

use inchworm_dimensions::CompatPolicy;
use inchworm_units::{Converter, Unit};

use crate::QuantityError;

/// The plan of a sum or a difference: the conversion of each side, `None` to take it as it is, and
/// the unit of the result.
pub(crate) struct BinaryPlan {
    pub(crate) left: Option<Converter>,
    pub(crate) right: Option<Converter>,
    pub(crate) unit: Unit,
}

/// The conversions of `left` and `right`, and the unit, of `left + right`.
pub(crate) fn sum_plan(
    left: &Unit,
    right: &Unit,
    policy: &CompatPolicy,
) -> Result<BinaryPlan, QuantityError> {
    match (left, right) {
        (Unit::Delta(_), Unit::Delta(_)) => Ok(BinaryPlan {
            left: None,
            right: Some(right.converter_to_with(left, policy)?),
            unit: left.clone(),
        }),
        (Unit::Point(point), Unit::Delta(_)) => {
            let delta = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: None,
                right: Some(right.converter_to_with(&delta, policy)?),
                unit: left.clone(),
            })
        }
        (Unit::Delta(_), Unit::Point(point)) => {
            let delta = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: Some(left.converter_to_with(&delta, policy)?),
                right: None,
                unit: right.clone(),
            })
        }
        (Unit::Point(_), Unit::Point(_)) => Err(QuantityError::ReadingPlusReading {
            left: left.to_string(),
            right: right.to_string(),
        }),
    }
}

/// The conversions of `left` and `right`, and the unit, of `left - right`.
pub(crate) fn difference_plan(
    left: &Unit,
    right: &Unit,
    policy: &CompatPolicy,
) -> Result<BinaryPlan, QuantityError> {
    match (left, right) {
        (Unit::Delta(_), Unit::Delta(_)) => Ok(BinaryPlan {
            left: None,
            right: Some(right.converter_to_with(left, policy)?),
            unit: left.clone(),
        }),
        (Unit::Point(point), Unit::Delta(_)) => {
            let delta = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: None,
                right: Some(right.converter_to_with(&delta, policy)?),
                unit: left.clone(),
            })
        }
        (Unit::Delta(left), Unit::Point(right)) => Err(QuantityError::DifferenceMinusReading {
            left: left.to_string(),
            right: right.to_string(),
        }),
        (Unit::Point(point), Unit::Point(_)) => {
            let unit_out = Unit::Delta(point.delta().clone());
            Ok(BinaryPlan {
                left: None,
                right: Some(right.converter_to_with(left, policy)?),
                unit: unit_out,
            })
        }
    }
}
