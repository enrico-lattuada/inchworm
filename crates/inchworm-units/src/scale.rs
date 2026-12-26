use std::{
    fmt,
    hash::{Hash, Hasher},
    sync::Arc,
};

use inchworm_dimensions::{CompatPolicy, Dimension};

use crate::{
    Converter, DeltaUnit, ScaleDef, UnitError, UnitRegistryId,
    atom_ids::{ScaleId, check_same_registry},
    converter::{Endpoint, converter_between},
};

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

    /// Returns whether this scale's zero is placed on `other`, directly or through other scales.
    ///
    /// One-directional, and false for the scale itself: height above an airfield is placed on
    /// altitude, and altitude is placed on neither.
    pub(crate) fn is_placed_on(&self, other: &ScaleData) -> bool {
        std::iter::successors(self.anchor.as_ref(), |anchor| {
            anchor.reference.anchor.as_ref()
        })
        .any(|anchor| anchor.reference.as_ref() == other)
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

    /// How far this scale's zero lies above its root's zero, in the scale's unit.
    pub(crate) fn origin(&self) -> f64 {
        self.0.origin
    }

    /// Returns whether the two scales place their zeros, directly or through other scales, on
    /// the same root, so that where one zero lies relative to the other is known.
    ///
    /// Height above an airfield is related to the altitude it is defined on, and to every other
    /// scale defined on that altitude. Altitude and position along a road are not related, though
    /// both are in metres. A scale is related to itself, and scales of different registries are
    /// never related.
    pub fn is_related_to(&self, other: &Scale) -> bool {
        self.0.root == other.0.root
    }

    /// Returns the converter from a value on this scale to the value of the same position on
    /// `target`.
    ///
    /// From height above an airfield in feet, with its zero at 250 m of altitude, to altitude in
    /// metres, the converter has factor `0.3048` and offset `250`: `100` becomes `280.48`.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::CrossRegistry`] if the two scales come from different registries.
    /// Returns [`UnitError::UnrelatedScales`] if the scales are not
    /// [related](Self::is_related_to), whatever their units.
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the numerical factor of either scale's
    /// unit, relative to the base units, overflows or underflows.
    /// Returns [`UnitError::ConversionOutOfRange`] if the factor or the offset is not
    /// representable.
    pub fn converter_to(&self, target: &Scale) -> Result<Converter, UnitError> {
        check_same_registry(Some(self.registry_id()), Some(target.registry_id()))?;
        if !self.is_related_to(target) {
            return Err(UnitError::UnrelatedScales {
                left: self.to_string(),
                right: target.to_string(),
            });
        }
        converter_between(
            Endpoint::of_scale(self),
            Endpoint::of_scale(target),
            &CompatPolicy::strict(),
        )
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

    /// `m`, `ft`, and four scales. Three are related: the root `altitude` in `m`,
    /// `above_airfield` in `ft` with its zero at 250 on `altitude`, and `above_tower` in `m`
    /// with its zero at 100 on `above_airfield`. `road_position` is another root in `m`.
    struct Heights {
        registry_id: UnitRegistryId,
        meter: DeltaUnit,
        foot: DeltaUnit,
        altitude: ScaleAtom,
        above_airfield: ScaleAtom,
        above_tower: ScaleAtom,
        road_position: ScaleAtom,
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
        let above_tower = make_scale_atom(
            registry_id,
            "above_tower",
            &meter,
            Some((&above_airfield, 100.0)),
        );
        let road_position = make_scale_atom(registry_id, "road_position", &meter, None);
        Heights {
            registry_id,
            meter,
            foot,
            altitude,
            above_airfield,
            above_tower,
            road_position,
        }
    }

    impl Heights {
        /// The three related scales.
        fn related(&self) -> [Scale; 3] {
            [&self.altitude, &self.above_airfield, &self.above_tower].map(Scale::from_atom)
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
                altitude,
                above_tower,
                ..
            } = heights();
            // 100 ft above the airfield is 30.48 m above it, so 280.48 m of altitude.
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

    mod is_placed_on {
        use super::*;

        #[test]
        fn scale_is_not_placed_on_itself() {
            let Heights {
                altitude,
                above_airfield,
                ..
            } = heights();
            assert!(!altitude.is_placed_on(&altitude));
            assert!(!above_airfield.is_placed_on(&above_airfield));
        }

        #[test]
        fn scale_is_placed_on_its_reference() {
            let Heights {
                altitude,
                above_airfield,
                ..
            } = heights();
            assert!(above_airfield.is_placed_on(&altitude));
        }

        #[test]
        fn scale_is_placed_on_its_root_through_a_chain() {
            let Heights {
                altitude,
                above_tower,
                ..
            } = heights();
            assert!(above_tower.is_placed_on(&altitude));
        }

        #[test]
        fn reference_is_not_placed_on_the_scale() {
            let Heights {
                altitude,
                above_airfield,
                above_tower,
                ..
            } = heights();
            assert!(!altitude.is_placed_on(&above_airfield));
            assert!(!above_airfield.is_placed_on(&above_tower));
        }

        #[test]
        fn scale_is_not_placed_on_an_unrelated_root() {
            let Heights {
                above_tower,
                road_position,
                ..
            } = heights();
            assert!(!above_tower.is_placed_on(&road_position));
        }

        #[test]
        fn scales_with_the_same_reference_are_not_placed_on_each_other() {
            let Heights {
                registry_id,
                meter,
                altitude,
                above_airfield,
                ..
            } = heights();
            let above_hill =
                make_scale_atom(registry_id, "above_hill", &meter, Some((&altitude, 400.0)));
            assert!(!above_hill.is_placed_on(&above_airfield));
            assert!(!above_airfield.is_placed_on(&above_hill));
        }
    }

    mod is_related_to {
        use super::*;

        #[test]
        fn scale_is_related_to_itself() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let above_airfield = Scale::from_atom(&fixture.above_airfield);
            assert!(altitude.is_related_to(&altitude));
            assert!(above_airfield.is_related_to(&above_airfield));
        }

        #[test]
        fn scale_is_related_to_its_reference() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let above_airfield = Scale::from_atom(&fixture.above_airfield);
            assert!(above_airfield.is_related_to(&altitude));
        }

        #[test]
        fn scale_is_related_to_its_root_through_a_chain() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let above_tower = Scale::from_atom(&fixture.above_tower);
            assert!(above_tower.is_related_to(&altitude));
        }

        #[test]
        fn scales_with_the_same_reference_are_related() {
            let fixture = heights();
            let above_hill = make_scale_atom(
                fixture.registry_id,
                "above_hill",
                &fixture.meter,
                Some((&fixture.altitude, 400.0)),
            );
            let above_hill = Scale::from_atom(&above_hill);
            let above_airfield = Scale::from_atom(&fixture.above_airfield);
            assert!(above_hill.is_related_to(&above_airfield));
        }

        #[test]
        fn roots_with_the_same_unit_are_unrelated() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let road_position = Scale::from_atom(&fixture.road_position);
            assert_eq!(altitude.unit(), road_position.unit());
            assert!(!altitude.is_related_to(&road_position));
        }

        #[test]
        fn scale_is_unrelated_to_a_root_it_is_not_defined_on() {
            let fixture = heights();
            let above_tower = Scale::from_atom(&fixture.above_tower);
            let road_position = Scale::from_atom(&fixture.road_position);
            assert!(!above_tower.is_related_to(&road_position));
        }

        #[test]
        fn is_symmetric() {
            let fixture = heights();
            let mut scales = fixture.related().to_vec();
            scales.push(Scale::from_atom(&fixture.road_position));
            for left in &scales {
                for right in &scales {
                    assert_eq!(
                        left.is_related_to(right),
                        right.is_related_to(left),
                        "{left} and {right}"
                    );
                }
            }
        }

        #[test]
        fn scales_of_different_registries_are_unrelated() {
            let altitude_1 = Scale::from_atom(&heights().altitude);
            let altitude_2 = Scale::from_atom(&heights().altitude);
            assert!(!altitude_1.is_related_to(&altitude_2));
        }
    }

    mod converter_to {
        use super::*;

        #[test]
        fn same_scale_gives_identity() {
            let fixture = heights();
            for scale in fixture.related() {
                let converter = scale.converter_to(&scale).unwrap();
                assert_eq!(converter.factor(), 1.0, "{scale}");
                assert_eq!(converter.offset(), 0.0, "{scale}");
            }
        }

        #[test]
        fn converts_the_unit_and_adds_the_zero() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let above_airfield = Scale::from_atom(&fixture.above_airfield);
            let converter = above_airfield.converter_to(&altitude).unwrap();
            assert_close(converter.factor(), 0.3048);
            assert_close(converter.offset(), 250.0);
            // 100 ft above the airfield is 30.48 m above it, so 280.48 m of altitude.
            assert_close(converter.apply(100.0), 280.48);
            assert!(!converter.is_linear());
        }

        #[test]
        fn converts_back_from_the_reference() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let above_airfield = Scale::from_atom(&fixture.above_airfield);
            let converter = altitude.converter_to(&above_airfield).unwrap();
            assert_close(converter.apply(250.0), 0.0);
            assert_close(converter.apply(280.48), 100.0);
        }

        #[test]
        fn converts_along_a_chain() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let above_tower = Scale::from_atom(&fixture.above_tower);
            // 20 m above the tower's zero, which is at 280.48 m of altitude.
            let converter = above_tower.converter_to(&altitude).unwrap();
            assert_close(converter.apply(20.0), 300.48);
        }

        #[test]
        fn converts_between_scales_with_the_same_reference() {
            let fixture = heights();
            let above_hill = make_scale_atom(
                fixture.registry_id,
                "above_hill",
                &fixture.meter,
                Some((&fixture.altitude, 400.0)),
            );
            let above_hill = Scale::from_atom(&above_hill);
            let above_airfield = Scale::from_atom(&fixture.above_airfield);
            // 100 ft above the airfield is 280.48 m of altitude, 119.52 m below the hill.
            let converter = above_airfield.converter_to(&above_hill).unwrap();
            assert_close(converter.apply(100.0), -119.52);
        }

        #[test]
        fn rejects_unrelated_scales_with_the_same_unit() {
            let fixture = heights();
            let altitude = Scale::from_atom(&fixture.altitude);
            let road_position = Scale::from_atom(&fixture.road_position);
            let actual = altitude.converter_to(&road_position).unwrap_err();
            let expected = UnitError::UnrelatedScales {
                left: "altitude".into(),
                right: "road_position".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_scale_from_another_registry() {
            let fixture_1 = heights();
            let fixture_2 = heights();
            let altitude_1 = Scale::from_atom(&fixture_1.altitude);
            let altitude_2 = Scale::from_atom(&fixture_2.altitude);
            let actual = altitude_1.converter_to(&altitude_2).unwrap_err();
            let expected = UnitError::CrossRegistry {
                left: fixture_1.registry_id,
                right: fixture_2.registry_id,
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_factor_out_of_range() {
            let Heights {
                registry_id,
                meter,
                altitude,
                ..
            } = heights();
            // Each unit converts to and from `m`; only the pair is out of range.
            let huge = make_derived_atom(registry_id, "huge", &meter, Factor::new(1e200).unwrap());
            let tiny = make_derived_atom(registry_id, "tiny", &meter, Factor::new(1e-200).unwrap());
            let in_huge = make_scale_atom(
                registry_id,
                "altitude_in_huge",
                &DeltaUnit::from_atom(&huge),
                Some((&altitude, 0.0)),
            );
            let in_tiny = make_scale_atom(
                registry_id,
                "altitude_in_tiny",
                &DeltaUnit::from_atom(&tiny),
                Some((&altitude, 0.0)),
            );
            let actual = Scale::from_atom(&in_huge)
                .converter_to(&Scale::from_atom(&in_tiny))
                .unwrap_err();
            let expected = UnitError::ConversionOutOfRange {
                from: "altitude_in_huge".into(),
                to: "altitude_in_tiny".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_offset_out_of_range() {
            let Heights {
                registry_id,
                meter,
                altitude,
                ..
            } = heights();
            let millimeter =
                make_derived_atom(registry_id, "mm", &meter, Factor::new(1e-3).unwrap());
            // The zero is representable in `m`, and 1000 times too large in `mm`.
            let far = make_scale_atom(registry_id, "far", &meter, Some((&altitude, f64::MAX)));
            let altitude_in_mm = make_scale_atom(
                registry_id,
                "altitude_in_mm",
                &DeltaUnit::from_atom(&millimeter),
                Some((&altitude, 0.0)),
            );
            let actual = Scale::from_atom(&far)
                .converter_to(&Scale::from_atom(&altitude_in_mm))
                .unwrap_err();
            let expected = UnitError::ConversionOutOfRange {
                from: "far".into(),
                to: "altitude_in_mm".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn round_trips(from in 0..3usize, to in 0..3usize, x in -1e6..1e6f64) {
                let scales = heights().related();
                let there = scales[from].converter_to(&scales[to]).unwrap();
                let back = scales[to].converter_to(&scales[from]).unwrap();
                assert_close(back.apply(there.apply(x)), x);
            }

            #[test]
            fn composes(
                from in 0..3usize,
                via in 0..3usize,
                to in 0..3usize,
                x in -1e6..1e6f64
            ) {
                let scales = heights().related();
                let first = scales[from].converter_to(&scales[via]).unwrap();
                let second = scales[via].converter_to(&scales[to]).unwrap();
                let direct = scales[from].converter_to(&scales[to]).unwrap();
                assert_close(second.apply(first.apply(x)), direct.apply(x));
            }
        }
    }
}
