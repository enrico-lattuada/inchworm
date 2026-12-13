//! [`Entry`] and [`UnitTable`]: a registry's named units, by name, symbol, and alias.

use std::collections::HashMap;

use crate::{
    DeltaUnit, PointUnit, Unit,
    atom::{PointAtom, UnitAtom},
    fold::lookup_key,
};

/// What a registered name refers to.
pub(super) enum Entry {
    Delta(UnitAtom),
    Point(PointAtom),
}

impl Entry {
    /// The registered name of this entry's unit.
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Delta(atom) => &atom.name,
            Self::Point(atom) => &atom.name,
        }
    }

    /// The registered symbol of this entry's unit.
    pub(super) fn symbol(&self) -> &str {
        match self {
            Self::Delta(atom) => &atom.symbol,
            Self::Point(atom) => &atom.symbol,
        }
    }

    /// The aliases of this entry's unit.
    pub(super) fn aliases(&self) -> &[Box<str>] {
        match self {
            Self::Delta(atom) => &atom.aliases,
            Self::Point(atom) => &atom.aliases,
        }
    }

    /// The unit value this entry refers to.
    pub(super) fn to_unit(&self) -> Unit {
        match self {
            Self::Delta(atom) => Unit::Delta(DeltaUnit::from_atom(atom)),
            Self::Point(atom) => Unit::Point(PointUnit::from_atom(atom)),
        }
    }
}

/// The named units of a registry. No identifier names two units, look-alikes folded, and every
/// symbol and alias finds its unit.
#[derive(Default)]
pub(super) struct UnitTable {
    /// Every unit, by its folded name.
    by_name: HashMap<Box<str>, Entry>,
    /// Every folded symbol and alias, mapped to its unit's folded name.
    by_ident: HashMap<Box<str>, Box<str>>,
}

impl UnitTable {
    /// The unit registered as `ident`: its name, symbol, or an alias, look-alikes folded.
    pub(super) fn find(&self, ident: &str) -> Option<&Entry> {
        let key = lookup_key(ident);
        self.by_name.get(key.as_ref()).or_else(|| {
            self.by_ident
                .get(key.as_ref())
                .and_then(|canonical| self.by_name.get(canonical))
        })
    }

    /// Returns whether `candidate` is a unit name, symbol, or alias.
    pub(super) fn is_taken(&self, candidate: &str) -> bool {
        let key = lookup_key(candidate);
        self.by_name.contains_key(key.as_ref()) || self.by_ident.contains_key(key.as_ref())
    }

    /// Every registered unit, in no particular order.
    pub(super) fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.by_name.values()
    }

    /// Unchecked: stores `entry`. Callers must check first that its name, symbol, and aliases
    /// are not [taken](Self::is_taken) and do not repeat each other (a symbol may equal its own
    /// unit's name).
    pub(super) fn insert(&mut self, entry: Entry) {
        debug_assert!(
            [entry.name(), entry.symbol()]
                .into_iter()
                .chain(entry.aliases().iter().map(AsRef::as_ref))
                .all(|ident| !self.is_taken(ident)),
            "an identifier of {} is taken",
            entry.name()
        );
        let key = lookup_key(entry.name());
        self.by_ident
            .insert(lookup_key(entry.symbol()).into(), key.as_ref().into());
        for alias in entry.aliases() {
            self.by_ident
                .insert(lookup_key(alias).into(), key.as_ref().into());
        }
        self.by_name.insert(key.as_ref().into(), entry);
    }

    /// Removes the unit registered as `ident`, with its symbol and aliases, and returns it;
    /// `None` if there is none.
    pub(super) fn remove(&mut self, ident: &str) -> Option<Entry> {
        let entry = self.find(ident)?;
        let name: Box<str> = lookup_key(entry.name()).into();
        let entry = self.by_name.remove(&name).expect("found above");
        self.by_ident.remove(lookup_key(entry.symbol()).as_ref());
        for alias in entry.aliases() {
            self.by_ident.remove(lookup_key(alias).as_ref());
        }
        Some(entry)
    }
}

#[cfg(test)]
mod tests {
    use inchworm_dimensions::Dimension;

    use super::*;
    use crate::{
        UnitId, UnitRegistryId,
        atom::{AtomData, AtomKind},
    };

    /// A base entry `name`/`symbol` with `aliases`.
    fn entry(name: &str, symbol: &str, aliases: &[&str]) -> Entry {
        Entry::Delta(UnitAtom::new(AtomData {
            id: UnitId::next(),
            registry_id: UnitRegistryId::next(),
            name: name.into(),
            symbol: symbol.into(),
            dimension: Dimension::dimensionless(),
            prefix_families: Box::default(),
            kind: AtomKind::Base,
            aliases: aliases.iter().map(|&alias| alias.into()).collect(),
        }))
    }

    /// `meter`/`m` (alias `metre`) and `second`/`s`.
    fn table() -> UnitTable {
        let mut table = UnitTable::default();
        table.insert(entry("meter", "m", &["metre"]));
        table.insert(entry("second", "s", &[]));
        table
    }

    #[test]
    fn finds_a_unit_by_name_symbol_and_alias() {
        let table = table();
        for ident in ["meter", "m", "metre"] {
            assert_eq!(table.find(ident).map(Entry::name), Some("meter"), "{ident}");
            assert!(table.is_taken(ident), "{ident}");
        }
        assert!(table.find("km").is_none() && !table.is_taken("km"));
    }

    #[test]
    fn folds_look_alikes() {
        // Each pair once registered (as the symbol, or as an alias) and once typed.
        let pairs = [
            ("\u{212A}", "K"),       // kelvin sign, Latin K
            ("\u{3A9}", "\u{2126}"), // Greek omega, ohm sign
            ("\u{212B}", "\u{C5}"),  // angstrom sign, A with ring above
        ];
        for (registered, typed) in pairs.into_iter().flat_map(|(a, b)| [(a, b), (b, a)]) {
            let mut table = UnitTable::default();
            table.insert(entry("by_symbol", registered, &[]));
            table.insert(entry("by_alias", "x", &[&format!("{registered}x")]));
            let found = |ident: &str| table.find(ident).map(Entry::name);
            assert_eq!(
                found(typed),
                Some("by_symbol"),
                "{}",
                typed.escape_unicode()
            );
            assert_eq!(found(&format!("{typed}x")), Some("by_alias"));
            assert!(table.is_taken(typed));
        }
    }

    #[test]
    fn removes_a_unit_with_all_its_identifiers() {
        let mut table = table();
        let removed = table.remove("metre").unwrap(); // by an alias
        assert_eq!(removed.name(), "meter");
        for ident in ["meter", "m", "metre"] {
            assert!(!table.is_taken(ident), "{ident}");
        }
        assert!(table.remove("meter").is_none());
        assert_eq!(table.entries().count(), 1);
    }
}
