//! [`Bases`]: a registry's base units, one per axis.

use std::collections::HashMap;

use inchworm_dimensions::{Dimension, Exp};

use crate::{DeltaUnit, atom::UnitAtom};

/// The base units of a registry: one atom per axis, an irreducible dimension. A base unit of a
/// compound dimension (`N` for force, with `m` and `s` already bases) is stored under the one
/// axis it added (mass).
#[derive(Default)]
pub(super) struct Bases(HashMap<Dimension, UnitAtom>);

/// Why a dimension cannot take a new base unit.
#[derive(Debug, PartialEq)]
pub(super) enum AxisError {
    /// The dimension is irreducible and already has this base unit.
    Taken(UnitAtom),
    /// The dimension adds no axis, or more than one, or one at a power other than 1 or -1.
    Invalid,
}

impl Bases {
    /// Every base atom.
    pub(super) fn atoms(&self) -> impl Iterator<Item = &UnitAtom> {
        self.0.values()
    }

    /// The axis `atom` is the base unit of, if it is one.
    pub(super) fn axis_of(&self, atom: &UnitAtom) -> Option<&Dimension> {
        self.0
            .iter()
            .find(|(_, base)| base.id == atom.id)
            .map(|(axis, _)| axis)
    }

    /// The axis a new base unit of `dimension` would add: the one irreducible factor without a
    /// base unit, if it appears at power 1 or -1.
    ///
    /// # Errors
    ///
    /// Returns [`AxisError::Taken`] if `dimension` is irreducible and already has a base unit.
    /// Returns [`AxisError::Invalid`] if it adds no axis, or more than one, or one at another
    /// power.
    pub(super) fn axis_for(&self, dimension: &Dimension) -> Result<Dimension, AxisError> {
        let uncovered: Vec<(Dimension, Exp)> = dimension
            .irreducible_factors()
            .into_iter()
            .filter(|(factor, _)| !self.0.contains_key(factor))
            .collect();
        match uncovered.as_slice() {
            [(axis, exp)] if *exp == Exp::ONE || *exp == -Exp::ONE => Ok(axis.clone()),
            [] if dimension.is_irreducible() => Err(AxisError::Taken(self.0[dimension].clone())),
            _ => Err(AxisError::Invalid),
        }
    }

    /// The unit of the irreducible `dimension`, or `None` if it has none: its base unit, divided
    /// by the base units of the other factors when that base unit's dimension is compound.
    pub(super) fn unit_of(&self, dimension: &Dimension) -> Option<DeltaUnit> {
        let atom = self.0.get(dimension)?;
        let mut unit = DeltaUnit::from_atom(atom);
        let mut axis_exp = Exp::ONE;
        for (factor, exp) in atom.dimension.irreducible_factors() {
            if &factor == dimension {
                axis_exp = exp;
                continue;
            }
            // `/` and `pow` panic only on exponent overflow. These exponents come from the
            // canonical form of a dimension that was built without overflowing, and the
            // atoms divided out are distinct from the base unit's own.
            unit = unit / self.unit_of(&factor)?.pow(exp);
        }
        Some(if axis_exp == Exp::ONE {
            unit
        } else {
            unit.recip()
        })
    }

    /// Unchecked: stores `atom` as the base unit of `axis`. Callers must get `axis` from
    /// [`axis_for`](Self::axis_for) first.
    pub(super) fn insert(&mut self, axis: Dimension, atom: UnitAtom) {
        debug_assert!(!self.0.contains_key(&axis), "axis {axis} has a base unit");
        self.0.insert(axis, atom);
    }

    /// Forgets `atom` as a base unit, if it is one.
    pub(super) fn remove(&mut self, atom: &UnitAtom) {
        self.0.retain(|_, base| base.id != atom.id);
    }
}

#[cfg(test)]
mod tests {
    use inchworm_dimensions::DimRegistry;

    use super::*;
    use crate::{UnitRegistryId, test_utils::make_atom};

    /// Dimensions `length`, `mass`, `time`, `force` (`mass * length / time^2`), and `area`
    /// (`length^2`).
    fn dims() -> (Dimension, Dimension, Dimension, Dimension, Dimension) {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mass = dims.add_base("mass", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let force = dims
            .add_derived_expr("force", "mass * length / time^2")
            .unwrap();
        let area = dims.add_derived_expr("area", "length^2").unwrap();
        (length, mass, time, force, area)
    }

    /// The base units of one registry, whose units can therefore be combined.
    struct Fixture {
        bases: Bases,
        registry_id: UnitRegistryId,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                bases: Bases::default(),
                registry_id: UnitRegistryId::next(),
            }
        }

        /// Adds a base atom `symbol` of `dimension`, on the axis `axis_for` gives.
        fn add(&mut self, symbol: &str, dimension: &Dimension) -> UnitAtom {
            let atom = make_atom(self.registry_id, symbol, dimension.clone());
            let axis = self.bases.axis_for(dimension).unwrap();
            self.bases.insert(axis, atom.clone());
            atom
        }
    }

    #[test]
    fn an_irreducible_dimension_takes_one_base_unit() {
        let (length, ..) = dims();
        let mut fixture = Fixture::new();
        assert_eq!(fixture.bases.axis_for(&length), Ok(length.clone()));
        let meter = fixture.add("m", &length);
        assert_eq!(
            fixture.bases.axis_for(&length),
            Err(AxisError::Taken(meter))
        );
    }

    #[test]
    fn a_compound_dimension_adds_its_one_uncovered_axis() {
        let (length, mass, time, force, area) = dims();
        let mut fixture = Fixture::new();
        assert_eq!(fixture.bases.axis_for(&force), Err(AxisError::Invalid)); // three uncovered
        fixture.add("m", &length);
        assert_eq!(fixture.bases.axis_for(&area), Err(AxisError::Invalid)); // none uncovered
        fixture.add("s", &time);
        assert_eq!(fixture.bases.axis_for(&force), Ok(mass));
    }

    #[test]
    fn an_uncovered_axis_must_have_power_one_or_minus_one() {
        let mut dims = DimRegistry::new("test-reg");
        let time = dims.add_base("time", None).unwrap();
        dims.add_base("length", None).unwrap();
        let frequency = dims.add_derived_expr("frequency", "1 / time").unwrap();
        let area = dims.add_derived_expr("area", "length^2").unwrap();
        let mut fixture = Fixture::new();
        assert_eq!(fixture.bases.axis_for(&area), Err(AxisError::Invalid));
        assert_eq!(fixture.bases.axis_for(&frequency), Ok(time.clone()));
        fixture.add("Hz", &frequency);
        assert_eq!(fixture.bases.unit_of(&time).unwrap().to_string(), "1/Hz");
    }

    #[test]
    fn the_unit_of_an_axis_divides_out_the_other_bases() {
        let (length, mass, time, force, _) = dims();
        let mut fixture = Fixture::new();
        fixture.add("m", &length);
        fixture.add("s", &time);
        assert!(fixture.bases.unit_of(&mass).is_none());
        fixture.add("N", &force);
        assert_eq!(fixture.bases.unit_of(&length).unwrap().to_string(), "m");
        assert_eq!(fixture.bases.unit_of(&mass).unwrap().to_string(), "s^2*N/m");
    }

    #[test]
    fn removing_a_base_frees_its_axis() {
        let (length, ..) = dims();
        let mut fixture = Fixture::new();
        let meter = fixture.add("m", &length);
        assert_eq!(fixture.bases.axis_of(&meter), Some(&length));
        fixture.bases.remove(&meter);
        assert_eq!(fixture.bases.axis_of(&meter), None);
        assert_eq!(fixture.bases.axis_for(&length), Ok(length));
    }

    #[test]
    fn an_alias_of_an_axis_is_that_axis() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        dims.add_alias("distance", "length").unwrap();
        let distance = dims.get("distance").unwrap();
        let mut fixture = Fixture::new();
        let meter = fixture.add("m", &length);
        let taken = Err(AxisError::Taken(meter.clone()));
        assert_eq!(fixture.bases.axis_for(&distance), taken);
        assert_eq!(
            fixture.bases.unit_of(&distance),
            Some(DeltaUnit::from_atom(&meter))
        );
    }
}
