//! [`Named`] and [`NameTable`]: what a registry stores under a name, a symbol, and aliases.

use std::collections::HashMap;

use crate::fold::lookup_key;

/// Something registered under a name, a symbol, and aliases.
pub(super) trait Named {
    /// The registered name.
    fn name(&self) -> &str;

    /// The registered symbol.
    fn symbol(&self) -> &str;

    /// The registered aliases.
    fn aliases(&self) -> &[Box<str>];
}

/// The named entries of one kind in a registry. No identifier names two entries, look-alikes
/// folded, and every symbol and alias finds its entry.
pub(super) struct NameTable<T> {
    /// Every entry, by its folded name.
    by_name: HashMap<Box<str>, T>,
    /// Every folded symbol and alias, mapped to its entry's folded name.
    by_ident: HashMap<Box<str>, Box<str>>,
}

// Written by hand: the derive would require `T: Default`.
impl<T> Default for NameTable<T> {
    fn default() -> Self {
        Self {
            by_name: HashMap::new(),
            by_ident: HashMap::new(),
        }
    }
}

impl<T: Named> NameTable<T> {
    /// The entry registered as `ident`: its name, symbol, or an alias, look-alikes folded.
    pub(super) fn find(&self, ident: &str) -> Option<&T> {
        let key = lookup_key(ident);
        self.by_name.get(key.as_ref()).or_else(|| {
            self.by_ident
                .get(key.as_ref())
                .and_then(|canonical| self.by_name.get(canonical))
        })
    }

    /// Returns whether `candidate` is the name, symbol, or an alias of an entry.
    pub(super) fn is_taken(&self, candidate: &str) -> bool {
        let key = lookup_key(candidate);
        self.by_name.contains_key(key.as_ref()) || self.by_ident.contains_key(key.as_ref())
    }

    /// Every entry, in no particular order.
    pub(super) fn entries(&self) -> impl Iterator<Item = &T> {
        self.by_name.values()
    }

    /// Unchecked: stores `entry`. Callers must check first that its name, symbol, and aliases
    /// are not [taken](Self::is_taken) and do not repeat each other (a symbol may equal its own
    /// entry's name).
    pub(super) fn insert(&mut self, entry: T) {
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

    /// Removes the entry registered as `ident`, with its symbol and aliases, and returns it;
    /// `None` if there is none.
    pub(super) fn remove(&mut self, ident: &str) -> Option<T> {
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
    use super::*;

    /// The least a table can store.
    struct Label {
        name: Box<str>,
        symbol: Box<str>,
        aliases: Box<[Box<str>]>,
    }

    impl Named for Label {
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

    /// An entry `name`/`symbol` with `aliases`.
    fn entry(name: &str, symbol: &str, aliases: &[&str]) -> Label {
        Label {
            name: name.into(),
            symbol: symbol.into(),
            aliases: aliases.iter().map(|&alias| alias.into()).collect(),
        }
    }

    /// `meter`/`m` (alias `metre`) and `second`/`s`.
    fn table() -> NameTable<Label> {
        let mut table = NameTable::default();
        table.insert(entry("meter", "m", &["metre"]));
        table.insert(entry("second", "s", &[]));
        table
    }

    #[test]
    fn finds_an_entry_by_name_symbol_and_alias() {
        let table = table();
        for ident in ["meter", "m", "metre"] {
            assert_eq!(table.find(ident).map(Label::name), Some("meter"), "{ident}");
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
            let mut table = NameTable::default();
            table.insert(entry("by_symbol", registered, &[]));
            table.insert(entry("by_alias", "x", &[&format!("{registered}x")]));
            let found = |ident: &str| table.find(ident).map(Label::name);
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
    fn removes_an_entry_with_all_its_identifiers() {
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
