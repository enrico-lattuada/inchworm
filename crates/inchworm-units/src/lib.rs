//! # inchworm-units
//!
//! Named units built on inchworm-dimensions, with no magnitudes (see
//! inchworm-quantities). A [`UnitRegistry`] holds three kinds of unit:
//! - **base** units, one per irreducible dimension, possibly prefixed (`kg`, `cm`);
//! - **derived** delta units, `factor × definition` (`km`, `J`, `delta_degF`);
//! - **point** (affine) units, a delta unit plus an offset (`degC`, `degF`).
//!
//! Delta units compose into [`DeltaUnit`] values; [`Unit`] wraps either kind.
//! A [`Converter`] turns readings in one unit into readings in another.
//! Values never need their registry after creation: [`DeltaUnit::to_base`]
//! expands any unit to base units on its own.
//!
//! A registry also holds [`Scale`]s: a unit together with the position of its zero, such as
//! altitude above sea level in metres.
#![forbid(unsafe_code)]

mod atom;
mod atom_ids;
mod converter;
mod def;
mod delta;
mod error;
mod factor;
mod fold;
mod form;
#[cfg(feature = "toml")]
mod loader;
mod parse;
mod point;
mod registry;
mod scale;
#[cfg(feature = "toml")]
mod standard;
mod system;
#[cfg(test)]
mod test_utils;
mod unit;

pub use atom_ids::{UnitId, UnitRegistryId};
pub use converter::Converter;
pub use def::{BaseDef, DerivedDef, PointDef, ScaleDef};
pub use delta::DeltaUnit;
pub use error::UnitError;
pub use form::UnitForm;
pub use point::PointUnit;
pub use registry::UnitRegistry;
pub use scale::Scale;
pub use system::System;
pub use unit::Unit;
