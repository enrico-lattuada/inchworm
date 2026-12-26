use crate::scale::ScaleAtom;

use super::{Named, name_table::NameTable};

impl Named for ScaleAtom {
    fn name(&self) -> &str {
        &self.name
    }

    fn symbol(&self) -> &str {
        &self.symbol
    }

    fn aliases(&self) -> &[Box<str>] {
        &self.aliases
    }
}

pub(super) type ScaleTable = NameTable<ScaleAtom>;
