//! [`Entry`] and [`UnitTable`]: a registry's named units, by name, symbol, and alias.

use super::name_table::{NameTable, Named};
use crate::{
    DeltaUnit, PointUnit, Unit,
    atom::{PointAtom, UnitAtom},
};

/// What a registered name refers to.
pub(super) enum Entry {
    Delta(UnitAtom),
    Point(PointAtom),
}

impl Entry {
    /// The unit value this entry refers to.
    pub(super) fn to_unit(&self) -> Unit {
        match self {
            Self::Delta(atom) => Unit::Delta(DeltaUnit::from_atom(atom)),
            Self::Point(atom) => Unit::Point(PointUnit::from_atom(atom)),
        }
    }
}

impl Named for Entry {
    fn name(&self) -> &str {
        match self {
            Self::Delta(atom) => &atom.name,
            Self::Point(atom) => &atom.name,
        }
    }

    fn symbol(&self) -> &str {
        match self {
            Self::Delta(atom) => &atom.symbol,
            Self::Point(atom) => &atom.symbol,
        }
    }

    fn aliases(&self) -> &[Box<str>] {
        match self {
            Self::Delta(atom) => &atom.aliases,
            Self::Point(atom) => &atom.aliases,
        }
    }
}

/// The named units of a registry.
pub(super) type UnitTable = NameTable<Entry>;
