//! [`Systems`]: a registry's unit systems and its default one.

use std::collections::{BTreeMap, HashMap};

use inchworm_dimensions::Dimension;

use crate::{DeltaUnit, System, UnitError};

/// The unit systems of a registry, by name, and the default one, which is always among them.
#[derive(Default)]
pub(super) struct Systems {
    /// Every system, by its exact name.
    by_name: BTreeMap<Box<str>, System>,
    /// The name of the default system, if one is set.
    default: Option<Box<str>>,
}

impl Systems {
    /// The system named `name`, matched exactly.
    pub(super) fn get(&self, name: &str) -> Option<&System> {
        self.by_name.get(name)
    }

    /// Every system, sorted by name.
    pub(super) fn iter(&self) -> impl Iterator<Item = &System> {
        self.by_name.values()
    }

    /// The default system, if one is set.
    pub(super) fn default_system(&self) -> Option<&System> {
        self.default
            .as_deref()
            .and_then(|default| self.get(default))
    }

    /// Unchecked: stores `system`. Callers must check first that its name is free and its units
    /// are [consistent](check_units).
    pub(super) fn insert(&mut self, system: System) {
        debug_assert!(
            !self.by_name.contains_key(system.name()),
            "system name {} is taken",
            system.name()
        );
        self.by_name.insert(system.name().into(), system);
    }

    /// Makes the system named `name` the default; `false`, and no change, if there is none.
    pub(super) fn set_default(&mut self, name: &str) -> bool {
        if self.by_name.contains_key(name) {
            self.default = Some(name.into());
            true
        } else {
            false
        }
    }
}

/// Checks that `system`'s units can define it: each of a dimension that is not compound, no two
/// for one axis, and no two preferred units of one dimension.
///
/// # Errors
///
/// Returns [`UnitError::InvalidSystemUnit`] for a unit of a compound dimension (`m/s`).
/// Returns [`UnitError::DuplicateSystemUnit`] if two units share an axis, or two preferred units
/// a dimension.
pub(super) fn check_units(system: &System) -> Result<(), UnitError> {
    for unit in system.units() {
        if !unit.dimension().is_irreducible() {
            return Err(UnitError::InvalidSystemUnit {
                system: system.name().into(),
                unit: unit.to_string(),
            });
        }
    }
    for units in [system.units(), system.preferred_units()] {
        if let Some((unit, existing)) = first_shared_dimension(units) {
            return Err(UnitError::DuplicateSystemUnit {
                system: system.name().into(),
                unit: unit.to_string(),
                existing: existing.to_string(),
            });
        }
    }
    Ok(())
}

/// The first unit in `units` whose dimension equals an earlier one's, with that earlier unit.
fn first_shared_dimension(units: &[DeltaUnit]) -> Option<(&DeltaUnit, &DeltaUnit)> {
    let mut seen: HashMap<&Dimension, &DeltaUnit> = HashMap::new();
    units.iter().find_map(|unit| {
        seen.insert(unit.dimension(), unit)
            .map(|earlier| (unit, earlier))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{errors_match, mks_registry, parse_delta};

    /// The systems `SI` and `CGS`, with no default.
    fn systems() -> Systems {
        let mut systems = Systems::default();
        systems.insert(System::new("SI"));
        systems.insert(System::new("CGS"));
        systems
    }

    #[test]
    fn finds_systems_by_exact_name_in_name_order() {
        let systems = systems();
        assert_eq!(systems.get("SI").unwrap().name(), "SI");
        assert!(systems.get("si").is_none());
        let names: Vec<&str> = systems.iter().map(System::name).collect();
        assert_eq!(names, ["CGS", "SI"]);
    }

    #[test]
    fn the_default_is_always_a_known_system() {
        let mut systems = systems();
        assert!(systems.default_system().is_none());
        assert!(systems.set_default("CGS"));
        assert!(!systems.set_default("MKS"));
        assert_eq!(systems.default_system().unwrap().name(), "CGS");
    }

    /// Asserts that `check_units` rejects `system` with `expected`.
    #[track_caller]
    fn assert_rejected(system: &System, expected: &UnitError) {
        match check_units(system) {
            Ok(()) => panic!("expected {expected:?}, got Ok"),
            Err(actual) => assert!(
                errors_match(&actual, expected),
                "expected {expected:?}, got {actual:?}"
            ),
        }
    }

    #[test]
    fn accepts_one_unit_per_axis_and_one_preferred_unit_per_dimension() {
        let ureg = mks_registry();
        let system = System::new("CGS")
            .unit(&parse_delta(&ureg, "cm"))
            .unit(&parse_delta(&ureg, "s"))
            .preferred(&parse_delta(&ureg, "J"));
        assert!(check_units(&system).is_ok());
    }

    #[test]
    fn rejects_a_unit_of_a_compound_dimension() {
        let ureg = mks_registry();
        let system = System::new("odd").unit(&parse_delta(&ureg, "m/s"));
        let expected = UnitError::InvalidSystemUnit {
            system: "odd".into(),
            unit: "m/s".into(),
        };
        assert_rejected(&system, &expected);
    }

    #[test]
    fn rejects_two_units_for_one_axis() {
        let ureg = mks_registry();
        let system = System::new("odd")
            .unit(&parse_delta(&ureg, "cm"))
            .unit(&parse_delta(&ureg, "km"));
        let expected = UnitError::DuplicateSystemUnit {
            system: "odd".into(),
            unit: "km".into(),
            existing: "cm".into(),
        };
        assert_rejected(&system, &expected);
    }

    #[test]
    fn rejects_two_preferred_units_for_one_dimension() {
        let ureg = mks_registry();
        let system = System::new("odd")
            .preferred(&parse_delta(&ureg, "J"))
            .preferred(&parse_delta(&ureg, "kJ"));
        let expected = UnitError::DuplicateSystemUnit {
            system: "odd".into(),
            unit: "kJ".into(),
            existing: "J".into(),
        };
        assert_rejected(&system, &expected);
    }
}
