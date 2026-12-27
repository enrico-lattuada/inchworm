//! The crate's unified error type.
//!
//! [`UnitError`] covers every fallible operation in the crate: registry
//! mutation, expression parsing, exponent arithmetic.

use inchworm_dimensions::Dimension;
use thiserror::Error;

use crate::UnitRegistryId;

/// Everything that can go wrong when building, parsing, or combining units.
///
/// Implements [`std::error::Error`] via `thiserror`. `#[non_exhaustive]`: new
/// variants may be added without a breaking change, so external `match`es must
/// include a wildcard arm.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum UnitError {
    /// `name` (a unit or prefix name, or a symbol) is not a valid identifier
    #[error("name `{name}` is not a valid identifier")]
    InvalidName { name: String },

    /// `name` is already registered in `registry`, either as a unit name or as
    /// a prefix name.
    #[error("name `{name}` is already defined in registry `{registry}`")]
    DuplicateName { name: String, registry: String },

    /// `name` isn't a registered canonical name in `registry`.
    #[error("unknown unit `{name}` in registry `{registry}`")]
    UnknownUnit { name: String, registry: String },

    /// `name` isn't a registered prefix in `registry`.
    #[error("unknown prefix `{name}` in registry `{registry}`")]
    UnknownPrefix { name: String, registry: String },

    /// `name` cannot be combined with a prefix: its underlying unit was
    /// registered as non-prefixable (point units, for instance, are
    /// never prefixable).
    #[error("unit `{name}` in registry `{registry}` is not prefixable")]
    NotPrefixable { name: String, registry: String },

    /// `unit` takes prefixes, but not those of `family`, the family of `prefix`.
    #[error(
        "unit `{unit}` in registry `{registry}` does not take prefix `{prefix}` (family `{family}`)"
    )]
    PrefixNotAccepted {
        prefix: String,
        family: String,
        unit: String,
        registry: String,
    },

    /// A unit lists `family` among the prefix families it takes, but no prefix in `registry`
    /// belongs to it.
    #[error("no prefix in registry `{registry}` belongs to family `{family}`")]
    UnknownPrefixFamily { family: String, registry: String },

    /// The two operands' atoms were minted by different `UnitRegistry`
    /// instances.
    #[error("cannot mix units from registry `{left:?}` and registry `{right:?}`")]
    CrossRegistry {
        left: UnitRegistryId,
        right: UnitRegistryId,
    },

    /// `name`'s factor must be positive, finite, and not subnormal.
    #[error(
        "name `{name}`'s factor (`{factor}`) in registry `{registry}` must be \
        positive, finite, and not subnormal"
    )]
    InvalidFactor {
        name: String,
        registry: String,
        factor: f64,
    },

    /// `unit`'s numerical factor relative to the base units is not a positive finite `f64`:
    /// the product of its factors' numerical factors overflowed to infinity or underflowed
    /// below the smallest normal `f64`.
    #[error("numerical factor of unit `{unit}` relative to the base units overflows or underflows")]
    NumericalFactorOutOfRange { unit: String },

    /// `name`'s zero is NaN or infinite. A scale's zero is a position on its reference scale,
    /// so it must be a finite number.
    #[error("scale `{name}`'s zero (`{zero}`) in registry `{registry}` must be finite")]
    NonFiniteZero {
        name: String,
        registry: String,
        zero: f64,
    },

    /// `name` is a scale, and a unit expression takes units only.
    /// [`UnitRegistry::scale`](crate::UnitRegistry::scale) finds scales.
    #[error(
        "`{name}` is a scale in registry `{registry}`, not a unit, and cannot appear in a unit expression"
    )]
    ScaleInUnitExpression { name: String, registry: String },

    /// `left` and `right` are scales whose zeros are not placed, directly or through other
    /// scales, on a common scale. Where one zero lies relative to the other is then unknown, so
    /// nothing converts between them, even when they have the same unit.
    #[error(
        "cannot relate scales `{left}` and `{right}`: their zeros are not placed on a common scale"
    )]
    UnrelatedScales { left: String, right: String },

    /// `name` isn't a registered scale in `registry`.
    #[error("unknown scale `{name}` in registry `{registry}`")]
    UnknownScale { name: String, registry: String },

    /// `name` is a unit or a unit expression, and a scale was expected.
    /// [`UnitRegistry::get`](crate::UnitRegistry::get) and
    /// [`UnitRegistry::parse`](crate::UnitRegistry::parse) find units.
    #[error("`{name}` is a unit in registry `{registry}`, not a scale")]
    NotAScale { name: String, registry: String },

    /// `name` is a point unit (a reading such as `degC`), which cannot be multiplied, divided,
    /// or raised to a power. For a rate such as `degC/min`, use the delta unit: `K/min`.
    #[error("point unit `{name}` cannot be multiplied, divided, or raised to a power")]
    NotComposable { name: String },

    /// `name` cannot be a base unit: its dimension does not add exactly one new axis.
    #[error(
        "base unit `{name}` in registry `{registry}` must add exactly one irreducible \
        dimension without a base unit, at power 1 or -1"
    )]
    InvalidBaseDimension { name: String, registry: String },

    /// `name` cannot be a base unit: `existing` is already the base unit of its
    /// dimension. A registry has at most one base unit per irreducible dimension;
    /// define `name` as a derived unit of `existing` instead.
    #[error(
        "`{name}` cannot be a base unit in registry `{registry}`: \
        `{existing}` is already the base unit of its dimension"
    )]
    DuplicateBase {
        name: String,
        existing: String,
        registry: String,
    },

    /// A unit of system `system`, `unit`, does not have an irreducible dimension, so it is not
    /// the unit of one axis.
    #[error("unit `{unit}` of system `{system}` does not have an irreducible dimension")]
    InvalidSystemUnit { system: String, unit: String },

    /// Two units of system `system` share an axis, or two of its preferred units a dimension.
    #[error("units `{unit}` and `{existing}` of system `{system}` have the same dimension")]
    DuplicateSystemUnit {
        system: String,
        unit: String,
        existing: String,
    },

    /// No system named `name` in `registry`.
    #[error("unknown system `{name}` in registry `{registry}`")]
    UnknownSystem { name: String, registry: String },

    /// `name`'s offset is NaN or infinite. A point unit's offset is the reading
    /// of its zero in `delta` units, so it must be a finite number.
    #[error("point unit `{name}`'s offset (`{offset}`) in registry `{registry}` must be finite")]
    NonFiniteOffset {
        name: String,
        registry: String,
        offset: f64,
    },

    /// A unit expression failed to parse. `offset` is the byte offset
    /// into `src` where the error was detected.
    #[error("parse error at byte {offset}: {message} in `{src}`")]
    Parse {
        src: String,
        offset: usize,
        message: String,
    },

    /// `left` and `right` measure different physical quantities: their base
    /// signatures differ (e.g., `length` vs `time`), so no conversion exists.
    #[error(
        "cannot convert between dimensions `{left}` and `{right}`: \
        their base signatures differ"
    )]
    IncompatibleDimensions { left: Dimension, right: Dimension },

    /// `left` and `right` have the same base signature but are different kinds:
    /// they differ by a named dimensionless factor (e.g., `torque` vs `energy`,
    /// `angular_velocity` vs `frequency`). Converting would silently add or drop
    /// that factor, so it is refused.
    #[error(
        "dimensions `{left}` and `{right}` are only partially compatible (same base signature, \
         different kinds); to convert anyway, pass a `CompatPolicy` that permits them, such as \
         one with `CompatRule::Pair` of the two"
    )]
    PartiallyCompatibleDimensions { left: Dimension, right: Dimension },

    /// The conversion from `from` to `to` is not representable: the ratio of the
    /// two units' numerical factors overflows or underflows, or the offset between their
    /// origins is not finite. Each unit is valid on its own; only the pair is out of range.
    #[error("conversion from `{from}` to `{to}` overflows or underflows")]
    ConversionOutOfRange { from: String, to: String },

    /// `name` can't be removed because what is listed in `dependents` (sorted) still relies on
    /// it. For a unit: units that expand to it or are measured on it, scales measured in it
    /// (`scale <name>`), and systems that use it (`system <name>`). For a scale: the scales
    /// placed on it (`scale <name>`).
    #[error("cannot remove `{name}`: referenced by {dependents:?}")]
    RemovalBlocked {
        name: String,
        dependents: Vec<String>,
    },

    /// A TOML definition file or string couldn't be deserialized, or the file isn't UTF-8;
    /// the message describes what went wrong. Only constructed when the `toml` feature is enabled.
    #[cfg(feature = "toml")]
    #[error("invalid definition file: {0}")]
    DefinitionFile(String),

    /// The definition file at `path` couldn't be read; `source` says why.
    /// Only constructed when the `toml` feature is enabled.
    #[cfg(feature = "toml")]
    #[error("cannot read definition file `{}`", path.display())]
    Io {
        path: std::path::PathBuf,
        source: std::io::Error,
    },

    /// The definitions named in `names` (sorted) form a cycle, or depend on one.
    #[error("cyclic definition(s) involving {names:?}")]
    CyclicDefinition { names: Vec<String> },

    /// The underlying dimension algebra failed: exponent overflow,
    /// cross-registry dimensions, and so on.
    /// See [`DimensionError`](inchworm_dimensions::DimensionError) for detail.
    #[error(transparent)]
    Dimension(#[from] inchworm_dimensions::DimensionError),
}

/// The value of `result`; panics with the error's message, reported at the caller's location.
#[track_caller]
pub(crate) fn unwrap_or_panic<T>(result: Result<T, UnitError>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("{e}"),
    }
}
