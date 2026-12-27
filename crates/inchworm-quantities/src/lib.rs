//! # inchworm-quantities
//!
//! Quantities: a magnitude in a unit (`5 km`, `20 °C`), converted between units of the
//! same kind. Values on a scale: a magnitude and the scale it is read on, converted between
//! scales whose zeros are placed on a common scale. The magnitude can be any type
//! implementing [`Magnitude`].
//!
//! Re-exports `inchworm-dimensions` as [`dimensions`] and `inchworm-units` as [`units`].
#![forbid(unsafe_code)]

mod cmp;
mod compat;
mod display;
mod error;
mod magnitude;
mod ops;
mod parse;
mod quantity;
mod scale_value;
mod signature;
#[cfg(test)]
mod test_utils;

pub use compat::{CompatScope, global_policy, set_global_policy};
pub use error::QuantityError;
pub use magnitude::Magnitude;
pub use quantity::Quantity;
pub use scale_value::ScaleValue;
pub use signature::{
    Argument, Plan, Readings, Requirement, ResultUnit, Signature, SignatureBuilder,
};

pub use inchworm_dimensions as dimensions;
pub use inchworm_units as units;

pub use dimensions::{CompatPolicy, CompatRule};
