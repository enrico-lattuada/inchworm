use thiserror::Error;

/// Everything that can go wrong with quantities.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum QuantityError {
    /// Two readings in point units were added: only a reading and a difference add up.
    #[error(
        "cannot add two readings (`{left}` and `{right}`); subtract them for a difference, or add a difference to a reading"
    )]
    ReadingPlusReading { left: String, right: String },

    /// A reading was subtracted from a difference.
    #[error("cannot subtract a reading (`{right}`) from a difference (`{left}`)")]
    DifferenceMinusReading { left: String, right: String },

    /// A reading in a point unit was multiplied or divided by a number.
    #[error("cannot scale a reading (`{unit}`); convert it to a difference first")]
    ScaledReading { unit: String },

    /// A reading, in the point unit `unit`, was given where a function takes no reading.
    #[error("cannot take a reading (`{unit}`) here; convert it to a difference first")]
    ReadingArgument { unit: String },

    /// A reading and a difference were given where a function takes two of the same kind.
    #[error("cannot combine a reading and a difference (`{left}` and `{right}`) here")]
    ReadingAndDifference { left: String, right: String },

    /// A unit with a dimension, `unit`, was given where a function takes a dimensionless one.
    #[error("cannot take `{unit}` here: it is not dimensionless")]
    NotDimensionless { unit: String },

    /// A [`Signature`](crate::Signature) was applied to `found` units, not the `expected` one per
    /// argument.
    #[error("expected {expected} arguments, found {found}")]
    ArgumentCount { expected: usize, found: usize },

    /// The text before the first whitespace, `text`, is not a magnitude of the requested type.
    #[error("cannot read a magnitude from `{text}`")]
    InvalidMagnitude { text: String },

    /// The text `text` is a magnitude alone, where a value on a scale also names its scale.
    #[error("`{text}` has a magnitude but no scale name")]
    MissingScale { text: String },

    /// A tolerance was negative or not a number. `tolerance` is the tolerance in the unit the
    /// comparison was made in.
    #[error("cannot use `{tolerance}` as a tolerance: it is negative or not a number")]
    InvalidTolerance { tolerance: String },

    /// A unit operation failed: incompatible dimensions, a conversion out of range, ...
    /// See [`UnitError`](inchworm_units::UnitError) for detail.
    #[error(transparent)]
    Unit(#[from] inchworm_units::UnitError),
}

/// The value of `result`; panics with the error's message, reported at the caller's location.
#[track_caller]
pub(crate) fn unwrap_or_panic<T>(result: Result<T, QuantityError>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("{e}"),
    }
}
