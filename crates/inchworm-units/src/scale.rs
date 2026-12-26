use std::{
    fmt,
    hash::{Hash, Hasher},
    sync::Arc,
};

use inchworm_dimensions::Dimension;

use crate::{DeltaUnit, ScaleDef, UnitError, UnitRegistryId, atom_ids::ScaleId};

#[derive(Debug)]
pub(crate) struct ScaleData {
    pub id: ScaleId,
    pub registry_id: UnitRegistryId,
    pub name: Box<str>,
    pub symbol: Box<str>,
    pub aliases: Box<[Box<str>]>,
    /// The unit of a difference between two values on this scale.
    pub unit: DeltaUnit,
    /// Where this scale's zero sits on another scale; `None` for a root.
    pub anchor: Option<Anchor>,
    /// The scale every reference chain from this one ends at; its own id for a root.
    root: ScaleId,
    /// How far this scale's zero lies above its root's zero, in `unit`.
    origin: f64,
}

impl ScaleData {
    /// The data of a new scale in the registry `registry_id`, with a fresh identity. Its root
    /// and origin are derived from the definition's reference and zero.
    ///
    /// Unchecked apart from the origin: callers must validate the definition first.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the numerical factor of the unit or of
    /// the reference's unit, relative to the base units, overflows or underflows.
    /// Returns [`UnitError::ConversionOutOfRange`] if the zero, expressed in the scale's unit,
    /// is not representable.
    pub(crate) fn new(registry_id: UnitRegistryId, def: &ScaleDef) -> Result<Self, UnitError> {
        let anchor = def.anchor().map(|(reference, zero)| Anchor {
            reference: reference.atom().clone(),
            zero,
        });
        let origin = origin(def.unit(), anchor.as_ref())?;
        let id = ScaleId::next();
        let root = anchor.as_ref().map_or(id, |anchor| anchor.reference.root);
        Ok(Self {
            id,
            registry_id,
            name: def.name().into(),
            symbol: def.symbol().into(),
            aliases: def.aliases().into(),
            unit: def.unit().clone(),
            anchor,
            root,
            origin,
        })
    }
}

#[derive(Debug)]
pub(crate) struct Anchor {
    pub reference: ScaleAtom,
    /// The reference's value at this scale's zero, in the reference's unit.
    pub zero: f64,
}

pub(crate) type ScaleAtom = Arc<ScaleData>;

impl PartialEq for ScaleData {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ScaleData {}

impl Hash for ScaleData {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

/// A scale: a unit and the position of its zero, such as altitude above sea level in metres.
///
/// A scale is either a root, whose zero is its own, or it places its zero on a
/// [`reference`](Self::reference) scale, at the value [`zero`](Self::zero): height above an
/// airfield in feet has its zero at the airfield's altitude.
///
/// Equality is by registration: two separately registered scales are different even with the
/// same name, unit, and zero.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Scale(ScaleAtom);

impl Scale {
    /// Returns the scale of `atom`.
    pub(crate) fn from_atom(atom: &ScaleAtom) -> Self {
        Self(atom.clone())
    }

    /// The registered data of this scale.
    pub(crate) fn atom(&self) -> &ScaleAtom {
        &self.0
    }

    /// The scale's name.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// The scale's symbol.
    pub fn symbol(&self) -> &str {
        &self.0.symbol
    }

    /// The unit of a difference between two values on this scale.
    pub fn unit(&self) -> &DeltaUnit {
        &self.0.unit
    }

    /// The dimension of the scale's unit.
    pub fn dimension(&self) -> &Dimension {
        self.0.unit.dimension()
    }

    /// The scale's registry id.
    pub fn registry_id(&self) -> UnitRegistryId {
        self.0.registry_id
    }

    /// The scale this one places its zero on; `None` for a root.
    pub fn reference(&self) -> Option<Scale> {
        self.0
            .anchor
            .as_ref()
            .map(|anchor| Self::from_atom(&anchor.reference))
    }

    /// The value on the [`reference`](Self::reference) scale, in the reference's unit, at this
    /// scale's zero; `None` for a root.
    pub fn zero(&self) -> Option<f64> {
        self.0.anchor.as_ref().map(|anchor| anchor.zero)
    }

    /// Returns whether this scale has a zero of its own, placed on no other scale.
    pub fn is_root(&self) -> bool {
        self.0.anchor.is_none()
    }
}

impl fmt::Display for Scale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

/// How far a scale's zero lies above its root's zero, in `unit`: the reference's origin plus
/// the zero, both in the reference's unit, converted to `unit`.
///
/// # Errors
///
/// Returns [`UnitError::NumericalFactorOutOfRange`] if the numerical factor of `unit` or of the
/// reference's unit, relative to the base units, overflows or underflows.
/// Returns [`UnitError::ConversionOutOfRange`] if the ratio of the two units or the result is
/// not representable.
fn origin(unit: &DeltaUnit, anchor: Option<&Anchor>) -> Result<f64, UnitError> {
    let Some(anchor) = anchor else {
        // a root is its own origin
        return Ok(0.0);
    };
    let reference = &anchor.reference;
    let out_of_range = || UnitError::ConversionOutOfRange {
        from: reference.unit.to_string(),
        to: unit.to_string(),
    };
    // The reference's unit expressed in this scale's unit.
    let ratio = reference
        .unit
        .numerical_factor()?
        .checked_div(unit.numerical_factor()?)
        .ok_or_else(out_of_range)?;
    let origin = (reference.origin + anchor.zero) * ratio.value();
    if origin.is_finite() {
        Ok(origin)
    } else {
        Err(out_of_range())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        factor::Factor,
        test_utils::{assert_close, errors_match, make_atom, make_derived_atom, make_scale_atom},
    };
    use inchworm_dimensions::DimRegistry;

    #[test]
    fn scale_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Scale>();
    }

    /// `m`, `ft`, the root `altitude` in `m`, and `above_airfield` in `ft` with its zero at
    /// 250 on `altitude`.
    struct Heights {
        registry_id: UnitRegistryId,
        meter: DeltaUnit,
        foot: DeltaUnit,
        altitude: ScaleAtom,
        above_airfield: ScaleAtom,
    }

    fn heights() -> Heights {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length").unwrap();
        let registry_id = UnitRegistryId::next();
        let meter = DeltaUnit::from_atom(&make_atom(registry_id, "m", length));
        let foot_atom = make_derived_atom(registry_id, "ft", &meter, Factor::new(0.3048).unwrap());
        let foot = DeltaUnit::from_atom(&foot_atom);
        let altitude = make_scale_atom(registry_id, "altitude", &meter, None);
        let above_airfield = make_scale_atom(
            registry_id,
            "above_airfield",
            &foot,
            Some((&altitude, 250.0)),
        );
        Heights {
            registry_id,
            meter,
            foot,
            altitude,
            above_airfield,
        }
    }

    mod accessors {
        use super::*;

        #[test]
        fn expose_name_symbol_unit() {
            let Heights {
                foot,
                above_airfield,
                ..
            } = heights();
            let scale = Scale::from_atom(&above_airfield);
            assert_eq!(scale.name(), above_airfield.name.as_ref());
            assert_eq!(scale.symbol(), above_airfield.symbol.as_ref());
            assert_eq!(scale.unit(), &foot);
            assert_eq!(scale.atom(), &above_airfield);
        }

        #[test]
        fn dimension_is_the_unit_dimension() {
            let Heights {
                foot,
                above_airfield,
                ..
            } = heights();
            assert_eq!(
                Scale::from_atom(&above_airfield).dimension(),
                foot.dimension()
            );
        }

        #[test]
        fn registry_id_is_the_atom_registry() {
            let Heights {
                registry_id,
                altitude,
                ..
            } = heights();
            assert_eq!(Scale::from_atom(&altitude).registry_id(), registry_id);
        }

        #[test]
        fn root_has_no_reference_and_no_zero() {
            let Heights { altitude, .. } = heights();
            let scale = Scale::from_atom(&altitude);
            assert!(scale.is_root());
            assert_eq!(scale.reference(), None);
            assert_eq!(scale.zero(), None);
        }

        #[test]
        fn anchored_scale_exposes_reference_and_zero() {
            let Heights {
                altitude,
                above_airfield,
                ..
            } = heights();
            let scale = Scale::from_atom(&above_airfield);
            assert!(!scale.is_root());
            assert_eq!(scale.reference(), Some(Scale::from_atom(&altitude)));
            assert_eq!(scale.zero(), Some(250.0));
        }
    }

    mod equality {
        use super::*;

        #[test]
        fn clones_are_equal() {
            let Heights { altitude, .. } = heights();
            let scale = Scale::from_atom(&altitude);
            assert_eq!(scale, scale.clone());
        }

        #[test]
        fn separate_registrations_differ() {
            let Heights {
                registry_id,
                meter,
                altitude,
                ..
            } = heights();
            let altitude_2 = make_scale_atom(registry_id, "altitude", &meter, None);
            assert_ne!(Scale::from_atom(&altitude), Scale::from_atom(&altitude_2));
        }
    }

    mod display {
        use super::*;

        #[test]
        fn prints_symbol() {
            let Heights {
                meter, altitude, ..
            } = heights();
            let scale = Scale::from_atom(&altitude);
            assert_eq!(format!("{scale}"), "altitude");
            assert_ne!(format!("{scale}"), format!("{meter}"));
        }
    }

    mod origin {
        use super::*;

        #[test]
        fn root_is_its_own_origin() {
            let Heights { altitude, .. } = heights();
            assert_eq!(altitude.origin, 0.0);
            assert_eq!(altitude.root, altitude.id);
        }

        #[test]
        fn converts_the_zero_to_the_scale_unit() {
            let Heights { above_airfield, .. } = heights();
            assert_close(above_airfield.origin, 250.0 / 0.3048); // 820.21 ft
        }

        #[test]
        fn adds_up_along_a_chain() {
            let Heights {
                registry_id,
                meter,
                altitude,
                above_airfield,
                ..
            } = heights();
            // 100 ft above the airfield is 30.48 m above it, so 280.48 m of altitude.
            let above_tower = make_scale_atom(
                registry_id,
                "above_tower",
                &meter,
                Some((&above_airfield, 100.0)),
            );
            assert_close(above_tower.origin, 280.48);
            assert_eq!(above_tower.root, altitude.id);
        }

        #[test]
        fn rejects_origin_out_of_range() {
            let Heights {
                registry_id,
                meter,
                altitude,
                ..
            } = heights();
            let millimeter_atom =
                make_derived_atom(registry_id, "mm", &meter, Factor::new(1e-3).unwrap());
            let millimeter = DeltaUnit::from_atom(&millimeter_atom);
            let anchor = Anchor {
                reference: altitude,
                zero: f64::MAX,
            };
            let result = origin(&millimeter, Some(&anchor));
            let expected = UnitError::ConversionOutOfRange {
                from: "m".into(),
                to: "mm".into(),
            };
            assert!(matches!(result, Err(actual) if errors_match(&actual, &expected)));
        }
    }
}
