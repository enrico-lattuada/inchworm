//! [`PrefixedCache`]: the prefixed atoms a registry has interned.

use std::{
    collections::HashMap,
    sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use crate::{UnitError, UnitId, atom::UnitAtom};

/// Interned prefixed atoms, keyed by (stem id, prefix name), so `km`, `kilometer`, and `kmeter`
/// share one atom.
///
/// Only a memo: it grows under the lock and is pruned only through `&mut self`, so it is still
/// consistent after a thread panics while holding the lock, and a poisoned lock is recovered.
#[derive(Default)]
pub(super) struct PrefixedCache(RwLock<HashMap<(UnitId, Box<str>), UnitAtom>>);

impl PrefixedCache {
    fn read(&self) -> RwLockReadGuard<'_, HashMap<(UnitId, Box<str>), UnitAtom>> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashMap<(UnitId, Box<str>), UnitAtom>> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The atom for `prefix` on `stem`, built by `make` on first use. If two threads build it at
    /// once, both get the atom stored first.
    ///
    /// # Errors
    ///
    /// Returns the error of `make`, and stores nothing.
    pub(super) fn get_or_try_insert_with(
        &self,
        stem: UnitId,
        prefix: &str,
        make: impl FnOnce() -> Result<UnitAtom, UnitError>,
    ) -> Result<UnitAtom, UnitError> {
        let key = (stem, prefix.into());
        let cached = self.read().get(&key).cloned();
        if let Some(atom) = cached {
            return Ok(atom);
        }
        let atom = make()?;
        Ok(self.write().entry(key).or_insert(atom).clone())
    }

    /// Stores `atom` as `prefix` on `stem`: the base unit of a prefixed base (`kg` on `g`).
    pub(super) fn insert(&mut self, stem: UnitId, prefix: &str, atom: UnitAtom) {
        self.0
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((stem, prefix.into()), atom);
    }

    /// Forgets the atoms built on `stem`, which is being removed.
    pub(super) fn remove_stem(&mut self, stem: UnitId) {
        self.0
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(s, _), _| *s != stem);
    }

    /// Returns whether any atom built on `stem` is stored.
    #[cfg(test)]
    pub(super) fn has_stem(&self, stem: UnitId) -> bool {
        self.read().iter().any(|((s, _), _)| *s == stem)
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use inchworm_dimensions::Dimension;

    use super::*;
    use crate::{UnitRegistryId, test_utils::make_atom};

    /// A dimensionless atom `symbol`, in a registry of its own.
    fn atom(symbol: &str) -> UnitAtom {
        make_atom(UnitRegistryId::next(), symbol, Dimension::dimensionless())
    }

    #[test]
    fn builds_each_atom_once() {
        let cache = PrefixedCache::default();
        let (stem, km) = (UnitId::next(), atom("km"));
        let first = cache.get_or_try_insert_with(stem, "kilo", || Ok(km.clone()));
        let second = cache.get_or_try_insert_with(stem, "kilo", || panic!("built twice"));
        assert_eq!(first.unwrap(), km);
        assert_eq!(second.unwrap(), km);
    }

    #[test]
    fn keeps_nothing_when_building_fails() {
        let cache = PrefixedCache::default();
        let (stem, km) = (UnitId::next(), atom("km"));
        let failed = cache.get_or_try_insert_with(stem, "kilo", || {
            Err(UnitError::NumericalFactorOutOfRange { unit: "km".into() })
        });
        assert!(failed.is_err());
        let built = cache.get_or_try_insert_with(stem, "kilo", || Ok(km.clone()));
        assert_eq!(built.unwrap(), km);
    }

    #[test]
    fn a_racing_build_gets_the_atom_stored_first() {
        let cache = PrefixedCache::default();
        let (stem, km, late) = (UnitId::next(), atom("km"), atom("km"));
        // While `late` is being built, another caller stores `km` for the same key.
        let raced = cache.get_or_try_insert_with(stem, "kilo", || {
            cache.get_or_try_insert_with(stem, "kilo", || Ok(km.clone()))?;
            Ok(late.clone())
        });
        assert_eq!(raced.unwrap(), km);
    }

    #[test]
    fn finds_inserted_atoms_and_forgets_removed_stems() {
        let mut cache = PrefixedCache::default();
        let (gram, meter) = (UnitId::next(), UnitId::next());
        let (kg, km) = (atom("kg"), atom("km"));
        cache.insert(gram, "kilo", kg.clone());
        cache.insert(meter, "kilo", km.clone());
        let found = cache.get_or_try_insert_with(gram, "kilo", || panic!("not stored"));
        assert_eq!(found.unwrap(), kg);

        cache.remove_stem(gram);
        assert!(!cache.has_stem(gram));
        let kept = cache.get_or_try_insert_with(meter, "kilo", || panic!("pruned"));
        assert_eq!(kept.unwrap(), km);
        let rebuilt = atom("kg");
        let after = cache.get_or_try_insert_with(gram, "kilo", || Ok(rebuilt.clone()));
        assert_eq!(after.unwrap(), rebuilt);
    }

    #[test]
    fn recovers_from_a_poisoned_lock() {
        let cache = PrefixedCache::default();
        let (stem, km) = (UnitId::next(), atom("km"));
        cache
            .get_or_try_insert_with(stem, "kilo", || Ok(km.clone()))
            .unwrap();
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            let _guard = cache.write();
            panic!("poison the lock");
        }));
        assert!(panicked.is_err() && cache.0.is_poisoned());
        let found = cache.get_or_try_insert_with(stem, "kilo", || panic!("lost"));
        assert_eq!(found.unwrap(), km);
    }
}
