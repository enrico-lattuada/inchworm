//! Unit systems: a choice of units to express results in, over a registry's base units.

use inchworm_dimensions::Dimension;

use crate::{DeltaUnit, UnitError};

/// A unit system: units that replace the registry's base units on some axes (`cm` and `g` in
/// CGS), and preferred units to show results in (`erg` for energy in CGS).
///
/// A system never changes the registry's base units; it only chooses how to express a unit.
/// Axes it does not override keep their base unit, so a system may be partial (CGS keeps the
/// ampere).
///
/// The builder accepts any units; [`UnitRegistry::add_system`](crate::UnitRegistry::add_system)
/// checks them (one unit per axis, of an irreducible dimension; one preferred unit per
/// dimension).
#[derive(Debug, Clone)]
pub struct System {
    name: Box<str>,
    units: Vec<DeltaUnit>,
    preferred: Vec<DeltaUnit>,
}

impl System {
    /// An empty system named `name`: every axis keeps its base unit, and nothing is preferred.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            units: Vec::new(),
            preferred: Vec::new(),
        }
    }

    /// Adds `unit` as the system's unit of its dimension's axis (e.g., `cm` for `length`).
    #[must_use]
    pub fn unit(mut self, unit: &DeltaUnit) -> Self {
        self.units.push(unit.clone());
        self
    }

    /// Adds `unit` as the system's preferred unit for its dimension (e.g., `J` for `energy`).
    #[must_use]
    pub fn preferred(mut self, unit: &DeltaUnit) -> Self {
        self.preferred.push(unit.clone());
        self
    }

    /// This system's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The units that replace base units, one per axis (e.g., `cm`, `g` and `s` in CGS).
    pub fn units(&self) -> &[DeltaUnit] {
        &self.units
    }

    /// The preferred units, one per dimension (e.g., `dyn` and `erg` in CGS).
    pub fn preferred_units(&self) -> &[DeltaUnit] {
        &self.preferred
    }

    /// The system's unit of the axis `axis`, if it overrides it.
    fn unit_for(&self, axis: &Dimension) -> Option<&DeltaUnit> {
        self.units.iter().find(|unit| unit.dimension() == axis)
    }

    /// The preferred unit whose dimension equals `dimension`, if any. Equality is exact: for
    /// instance, torque (`energy / plane_angle`) does not find the preferred unit of `energy`.
    pub fn preferred_for(&self, dimension: &Dimension) -> Option<&DeltaUnit> {
        self.preferred
            .iter()
            .find(|preferred| preferred.dimension() == dimension)
    }

    /// `unit` expressed in this system's units, and the factor converting 1 `unit` to it:
    /// `N` in CGS is `(1e5, g·cm/s²)`.
    ///
    /// `unit` is expanded to base units, and each base unit the system overrides is replaced
    /// by the system's unit of that axis. Base units of compound dimensions (`newton` in a
    /// registry built on force) are not on a single axis, so they are kept as they are.
    ///
    /// # Errors
    ///
    /// Returns any error of [`DeltaUnit::to_base`], [`DeltaUnit::try_mul`],
    /// [`DeltaUnit::try_pow`], or [`DeltaUnit::converter_to`].
    pub fn reduce(&self, unit: &DeltaUnit) -> Result<(f64, DeltaUnit), UnitError> {
        let (_, base) = unit.to_base()?;
        let mut target = DeltaUnit::dimensionless();
        for (atom, exp) in base.factors().entries() {
            let base_unit = DeltaUnit::from_atom(atom);
            let replacement = self.unit_for(base_unit.dimension()).unwrap_or(&base_unit);
            target = target.try_mul(&replacement.try_pow(*exp)?)?;
        }
        let factor = unit.converter_to(&target)?.apply(1.0);
        Ok((factor, target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::{assert_close, parse_delta};
    use crate::{BaseDef, DerivedDef, UnitRegistry};
    use inchworm_dimensions::DimRegistry;

    /// A registry with SI base units (m, kg, s, A, rad), the prefixes kilo and centi, and the
    /// derived units N, J, W, Hz, dyn, erg, ft and lb.
    fn registry() -> UnitRegistry {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mass = dims.add_base("mass", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let current = dims.add_base("electric_current", None).unwrap();
        let angle = dims
            .add_dimensionless_expr("plane_angle", "length / length")
            .unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
        let si = ["si"];
        ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&si))
            .unwrap();
        ureg.add_base(
            BaseDef::new("gram", "g", &mass)
                .prefixes(&si)
                .prefixed("kilo"),
        )
        .unwrap();
        ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
        ureg.add_base(BaseDef::new("ampere", "A", &current))
            .unwrap();
        ureg.add_base(BaseDef::new("radian", "rad", &angle))
            .unwrap();
        for (name, symbol, definition) in [
            ("newton", "N", "kg m / s^2"),
            ("joule", "J", "N m"),
            ("watt", "W", "J / s"),
            ("hertz", "Hz", "1 / s"),
            ("dyne", "dyn", "1e-5 N"),
            ("erg", "erg", "1e-7 J"),
            ("foot", "ft", "0.3048 m"),
            ("pound", "lb", "0.45359237 kg"),
        ] {
            ureg.add_derived(DerivedDef::from_expr(name, symbol, definition))
                .unwrap();
        }
        ureg
    }

    fn cgs(ureg: &UnitRegistry) -> System {
        System::new("CGS")
            .unit(&parse_delta(ureg, "cm"))
            .unit(&parse_delta(ureg, "g"))
            .unit(&parse_delta(ureg, "s"))
            .preferred(&parse_delta(ureg, "dyn"))
            .preferred(&parse_delta(ureg, "erg"))
    }

    mod reduce {
        use super::*;

        #[test]
        fn replaces_the_base_units_the_system_overrides() {
            let ureg = registry();
            let cgs = cgs(&ureg);
            for (unit, factor, reduced) in [
                ("N", 1e5, "g cm / s^2"),
                ("W", 1e7, "g cm^2 / s^3"),
                ("km", 1e5, "cm"),
            ] {
                let (actual_factor, actual) = cgs.reduce(&parse_delta(&ureg, unit)).unwrap();
                assert_close(actual_factor, factor);
                assert_eq!(actual, parse_delta(&ureg, reduced), "{unit}");
            }
        }

        #[test]
        fn keeps_the_base_units_of_axes_it_does_not_override() {
            let ureg = registry();
            let (factor, reduced) = cgs(&ureg).reduce(&parse_delta(&ureg, "A")).unwrap();
            assert_close(factor, 1.0);
            assert_eq!(reduced, parse_delta(&ureg, "A"));
        }

        #[test]
        fn handles_fractional_exponents() {
            let ureg = registry();
            let (factor, reduced) = cgs(&ureg).reduce(&parse_delta(&ureg, "m^(1/2)")).unwrap();
            assert_close(factor, 10.0);
            assert_eq!(reduced, parse_delta(&ureg, "cm^(1/2)"));
        }

        #[test]
        fn reduces_to_imperial_units() {
            let ureg = registry();
            let fps = System::new("FPS")
                .unit(&parse_delta(&ureg, "ft"))
                .unit(&parse_delta(&ureg, "lb"))
                .unit(&parse_delta(&ureg, "s"));
            let (factor, reduced) = fps.reduce(&parse_delta(&ureg, "J")).unwrap();
            assert_close(factor, 1.0 / (0.45359237 * 0.3048 * 0.3048));
            assert_eq!(reduced, parse_delta(&ureg, "lb ft^2 / s^2"));
        }

        #[test]
        fn without_overrides_is_the_expansion_to_base_units() {
            let ureg = registry();
            let (factor, reduced) = System::new("base")
                .reduce(&parse_delta(&ureg, "km"))
                .unwrap();
            assert_close(factor, 1e3);
            assert_eq!(reduced, parse_delta(&ureg, "m"));
        }

        #[test]
        fn keeps_base_units_of_compound_dimensions() {
            // A registry built on force: `newton` is a base unit of `force`.
            let mut dims = DimRegistry::new("test-reg");
            let length = dims.add_base("length", None).unwrap();
            dims.add_base("mass", None).unwrap();
            let time = dims.add_base("time", None).unwrap();
            let force = dims
                .add_derived_expr("force", "mass * length / time^2")
                .unwrap();
            let mut ureg = UnitRegistry::new("test-ureg", dims);
            ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
            ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
                .unwrap();
            ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
            ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
            let system = System::new("cm").unit(&parse_delta(&ureg, "cm"));
            let (factor, reduced) = system.reduce(&parse_delta(&ureg, "N")).unwrap();
            assert_close(factor, 1.0);
            assert_eq!(reduced, parse_delta(&ureg, "N"));
        }
    }

    mod preferred_for {
        use super::*;

        #[test]
        fn finds_the_unit_of_an_equal_dimension() {
            let ureg = registry();
            let si = System::new("SI")
                .preferred(&parse_delta(&ureg, "J"))
                .preferred(&parse_delta(&ureg, "Hz"));
            for (unit, preferred) in [("kg m^2 / s^2", "J"), ("N m", "J"), ("1/s", "Hz")] {
                let dimension = parse_delta(&ureg, unit).dimension().clone();
                assert_eq!(
                    si.preferred_for(&dimension),
                    Some(&parse_delta(&ureg, preferred)),
                    "{unit}"
                );
            }
        }

        #[test]
        fn ignores_partially_compatible_dimensions() {
            let ureg = registry();
            let si = System::new("SI").preferred(&parse_delta(&ureg, "J"));
            // Torque is energy per angle: not the dimension of the joule.
            let torque = parse_delta(&ureg, "N m / rad").dimension().clone();
            assert!(si.preferred_for(&torque).is_none());
        }
    }
}
