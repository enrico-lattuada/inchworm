//! [`Prefix`] and [`PrefixTable`]: a registry's prefixes, by name and by symbol.

use std::collections::HashMap;

use crate::{factor::Factor, fold::lookup_key};

/// A named multiplicative prefix (e.g., SI's "kilo") that combines with a
/// prefixable unit atom to lazily derive a new, interned atom.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Prefix {
    /// Prefix name, e.g. "kilo".
    pub(super) name: Box<str>,
    /// Prefix symbol, e.g. "k".
    pub(super) symbol: Box<str>,
    /// Multiplicative factor, e.g. `1e3`.
    pub(super) factor: Factor,
    /// The family the prefix belongs to; units list the families they take.
    pub(super) family: Box<str>,
}

/// The prefixes of a registry. Every name and symbol is taken once, look-alikes folded, and
/// every symbol finds its prefix.
#[derive(Default)]
pub(super) struct PrefixTable {
    /// Every prefix, by its folded name.
    by_name: HashMap<Box<str>, Prefix>,
    /// Every folded symbol, mapped to its prefix's folded name.
    by_symbol: HashMap<Box<str>, Box<str>>,
}

impl PrefixTable {
    /// The prefix named or symbolised `name_or_symbol` (`kilo` or `k`), look-alikes folded.
    pub(super) fn find(&self, name_or_symbol: &str) -> Option<&Prefix> {
        let key = lookup_key(name_or_symbol);
        self.by_name.get(key.as_ref()).or_else(|| {
            self.by_symbol
                .get(key.as_ref())
                .and_then(|name| self.by_name.get(name))
        })
    }

    /// Returns whether `candidate` is a prefix name.
    pub(super) fn is_name(&self, candidate: &str) -> bool {
        self.by_name.contains_key(lookup_key(candidate).as_ref())
    }

    /// Returns whether `candidate` is a prefix name or symbol.
    pub(super) fn is_taken(&self, candidate: &str) -> bool {
        let key = lookup_key(candidate);
        self.by_name.contains_key(key.as_ref()) || self.by_symbol.contains_key(key.as_ref())
    }

    /// Returns whether some prefix belongs to `family`.
    pub(super) fn has_family(&self, family: &str) -> bool {
        self.by_name
            .values()
            .any(|prefix| prefix.family.as_ref() == family)
    }

    /// Unchecked: stores `prefix`. Callers must check first that its name and symbol are not
    /// [taken](Self::is_taken).
    pub(super) fn insert(&mut self, prefix: Prefix) {
        debug_assert!(
            !self.is_taken(&prefix.name) && !self.is_taken(&prefix.symbol),
            "prefix {} or its symbol is taken",
            prefix.name
        );
        let name: Box<str> = lookup_key(&prefix.name).into();
        self.by_symbol
            .insert(lookup_key(&prefix.symbol).into(), name.clone());
        self.by_name.insert(name, prefix);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prefix `name`/`symbol` of `family`, with factor 1000.
    fn prefix(name: &str, symbol: &str, family: &str) -> Prefix {
        Prefix {
            name: name.into(),
            symbol: symbol.into(),
            factor: Factor::new(1e3).unwrap(),
            family: family.into(),
        }
    }

    /// A table holding `kilo`/`k` in family `si`.
    fn table() -> PrefixTable {
        let mut table = PrefixTable::default();
        table.insert(prefix("kilo", "k", "si"));
        table
    }

    #[test]
    fn finds_a_prefix_by_name_and_by_symbol() {
        let table = table();
        assert_eq!(table.find("kilo").unwrap().name.as_ref(), "kilo");
        assert_eq!(table.find("k").unwrap().name.as_ref(), "kilo");
        assert!(table.find("mega").is_none());
    }

    #[test]
    fn folds_look_alikes() {
        // The micro sign U+00B5 and the Greek mu U+03BC, whichever one is registered.
        for (registered, typed) in [("\u{B5}", "\u{3BC}"), ("\u{3BC}", "\u{B5}")] {
            let mut table = PrefixTable::default();
            table.insert(prefix("micro", registered, "si"));
            let found = table.find(typed).map(|prefix| prefix.name.as_ref());
            assert_eq!(found, Some("micro"), "{}", typed.escape_unicode());
            assert!(table.is_taken(typed), "{}", typed.escape_unicode());
        }
    }

    #[test]
    fn tells_names_from_symbols() {
        let table = table();
        assert!(table.is_name("kilo") && table.is_taken("kilo"));
        assert!(!table.is_name("k") && table.is_taken("k"));
        assert!(!table.is_taken("m"));
    }

    #[test]
    fn knows_its_families() {
        let table = table();
        assert!(table.has_family("si"));
        assert!(!table.has_family("binary"));
    }
}
