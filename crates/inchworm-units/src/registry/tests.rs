use super::*;
use crate::test_utils::{
    assert_close, assert_expands_to, assert_scale_close, errors_match, mks_registry,
};
use crate::{BaseDef, DerivedDef, PointDef};

#[test]
fn registry_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<UnitRegistry>();
}

mod add_prefix {
    use super::*;

    #[test]
    fn rejects_invalid_factor() {
        let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
        for factor in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE / 2.0] {
            let actual = ureg.add_prefix("x", "x", factor, "si").unwrap_err();
            let expected = UnitError::InvalidScale {
                name: "x".into(),
                registry: "test-ureg".into(),
                scale: factor,
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    #[test]
    fn rejects_duplicate_name() {
        let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let actual = ureg.add_prefix("kilo", "K", 1e3, "si").unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "kilo".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_duplicate_symbol() {
        let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let actual = ureg.add_prefix("kilo2", "k", 1e3, "si").unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "k".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_look_alike_duplicate_symbol() {
        let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
        ureg.add_prefix("micro", "\u{B5}", 1e-6, "si").unwrap();
        let actual = ureg.add_prefix("mu", "\u{3BC}", 1e-6, "si").unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "\u{3BC}".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_name_equal_to_a_unit_name() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let actual = ureg.add_prefix("meter", "mt", 2.0, "si").unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "meter".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn allows_symbol_equal_to_a_unit_symbol() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        assert!(ureg.add_prefix("milli", "m", 1e-3, "si").is_ok());
    }
}

/// A registry with base units `m` and `s`, and the dimensions to try compound base units:
/// `mass`, which has no base unit, and `force` (`mass * length / time^2`).
struct ForceFixture {
    ureg: UnitRegistry,
    length: Dimension,
    mass: Dimension,
    force: Dimension,
}

fn force_fixture() -> ForceFixture {
    let mut dims = DimRegistry::new("test-reg");
    let length = dims.add_base("length", None).unwrap();
    let mass = dims.add_base("mass", None).unwrap();
    let time = dims.add_base("time", None).unwrap();
    let force = dims
        .add_derived_expr("force", "mass * length / time^2")
        .unwrap();
    let mut ureg = UnitRegistry::new("test-ureg", dims);
    ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
    ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
    ForceFixture {
        ureg,
        length,
        mass,
        force,
    }
}

mod add_base {
    use super::*;

    #[test]
    fn returns_unit_with_the_given_dimension() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let meter = ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        assert_eq!(meter.dimension(), &length);
    }

    #[test]
    fn rejects_duplicate_name() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let actual = ureg
            .add_base(BaseDef::new("meter", "M", &length))
            .unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "meter".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_name_equal_to_a_prefix_name() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let actual = ureg
            .add_base(BaseDef::new("kilo", "kl", &length))
            .unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "kilo".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_duplicate_symbol() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let actual = ureg
            .add_base(BaseDef::new("distance", "m", &length))
            .unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "m".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_look_alike_duplicate_symbol() {
        let mut dims = DimRegistry::new("test-reg");
        let resistance = dims.add_base("resistance", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("ohm", "\u{3A9}", &resistance))
            .unwrap();
        let actual = ureg
            .add_base(BaseDef::new("Ohm", "\u{2126}", &resistance))
            .unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "\u{2126}".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_name_equal_to_an_existing_symbol() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let actual = ureg.add_base(BaseDef::new("m", "M", &length)).unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "m".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn allows_symbol_equal_to_a_prefix_symbol() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("milli", "m", 1e-3, "si").unwrap();
        let meter = ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]));
        assert!(meter.is_ok());
    }

    #[test]
    fn rejects_dimension_from_another_registry() {
        let dims = DimRegistry::new("test-reg");
        let dims_id = dims.id();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let mut another_dims = DimRegistry::new("test-reg-2");
        let another_length = another_dims.add_base("length", None).unwrap();
        let actual = ureg
            .add_base(BaseDef::new("meter", "m", &another_length))
            .unwrap_err();
        let expected = UnitError::Dimension(DimensionError::CrossRegistry {
            left: dims_id,
            right: another_dims.id(),
        });
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_reducible_dimension() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let velocity = length.try_div(&time).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let actual = ureg
            .add_base(BaseDef::new("miles_per_hour", "mph", &velocity))
            .unwrap_err();
        let expected = UnitError::InvalidBaseDimension {
            name: "miles_per_hour".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_second_base_for_a_dimension() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let actual = ureg
            .add_base(BaseDef::new("foot", "ft", &length))
            .unwrap_err();
        let expected = UnitError::DuplicateBase {
            name: "foot".into(),
            existing: "meter".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_second_base_for_an_alias_dimension() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        dims.add_alias("distance", "length").unwrap();
        let distance = dims.get("distance").unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let actual = ureg
            .add_base(BaseDef::new("foot", "ft", &distance))
            .unwrap_err();
        let expected = UnitError::DuplicateBase {
            name: "foot".into(),
            existing: "meter".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn accepts_compound_dimension_adding_one_axis() {
        let ForceFixture {
            mut ureg, force, ..
        } = force_fixture();
        let newton = ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
        assert_eq!(newton.dimension(), &force);
    }

    #[test]
    fn rejects_compound_dimension_adding_no_axis() {
        let ForceFixture {
            mut ureg, length, ..
        } = force_fixture();
        let area = length.pow(Exp::int(2));
        let actual = ureg
            .add_base(BaseDef::new("square_meter", "m2", &area))
            .unwrap_err();
        let expected = UnitError::InvalidBaseDimension {
            name: "square_meter".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn rejects_axis_at_a_higher_power() {
        let ForceFixture {
            mut ureg,
            length,
            mass,
            ..
        } = force_fixture();
        let dimension = &length * &mass.pow(Exp::int(2));
        let actual = ureg
            .add_base(BaseDef::new("odd", "odd", &dimension))
            .unwrap_err();
        let expected = UnitError::InvalidBaseDimension {
            name: "odd".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    /// A registry with prefixes `kilo` (family `multiple`) and `milli` (family
    /// `submultiple`), and `gram` registered as `kilogram` taking `families`.
    fn gram_registry(families: &[&str]) -> Result<UnitRegistry, UnitError> {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "multiple").unwrap();
        ureg.add_prefix("milli", "m", 1e-3, "submultiple").unwrap();
        ureg.add_base(
            BaseDef::new("gram", "g", &mass)
                .prefixes(families)
                .prefixed("kilo"),
        )?;
        Ok(ureg)
    }

    #[test]
    fn prefixed_stem_takes_its_listed_families() {
        let ureg = gram_registry(&["multiple", "submultiple"]).unwrap();
        assert_expands_to(&ureg, "mg", 1e-6, "kg");
    }

    #[test]
    fn prefixed_stem_refuses_families_it_does_not_list() {
        let ureg = gram_registry(&["multiple"]).unwrap();
        let actual = ureg.parse("mg").unwrap_err();
        let expected = UnitError::PrefixNotAccepted {
            prefix: "milli".into(),
            family: "submultiple".into(),
            unit: "gram".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
        // The base itself is registered directly, so it still resolves.
        assert_expands_to(&ureg, "kg", 1.0, "kg");
    }

    #[test]
    fn prefixed_base_must_take_its_own_prefix_family() {
        let actual = gram_registry(&["submultiple"]).err().unwrap();
        let expected = UnitError::PrefixNotAccepted {
            prefix: "kilo".into(),
            family: "multiple".into(),
            unit: "gram".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_unknown_prefix_family() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "multiple").unwrap();
        let actual = ureg
            .add_base(BaseDef::new("meter", "m", &length).prefixes(&["multple"]))
            .unwrap_err();
        let expected = UnitError::UnknownPrefixFamily {
            family: "multple".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }
}

mod add_prefixed_base {
    use super::*;

    #[test]
    fn registers_base_and_stem() {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let kg = ureg
            .add_base(
                BaseDef::new("gram", "g", &mass)
                    .prefixes(&["si"])
                    .prefixed("k"),
            )
            .unwrap();
        let Some(Unit::Delta(g)) = ureg.get("g") else {
            panic!("g is not a DeltaUnit")
        };
        let (scale, base) = g.to_base().unwrap();
        assert_scale_close(scale, 1e-3);
        assert_eq!(base, kg);
    }

    #[test]
    fn cgs_centimeter_is_the_base() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
        let cm = ureg
            .add_base(
                BaseDef::new("meter", "m", &length)
                    .prefixes(&["si"])
                    .prefixed("centi"),
            )
            .unwrap();
        let Some(Unit::Delta(m)) = ureg.get("m") else {
            panic!("m is not a DeltaUnit")
        };
        let (scale, base) = m.to_base().unwrap();
        assert_scale_close(scale, 100.0);
        assert_eq!(base, cm);
    }

    #[test]
    fn rejects_unknown_prefix() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let actual = ureg
            .add_base(
                BaseDef::new("meter", "m", &length)
                    .prefixes(&["si"])
                    .prefixed("2"),
            )
            .unwrap_err();
        let expected = UnitError::UnknownPrefix {
            name: "2".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected))
    }

    #[test]
    fn rejects_prefix_whose_reciprocal_underflows() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("huge", "H", 1e308, "si").unwrap();
        let actual = ureg
            .add_base(
                BaseDef::new("meter", "m", &length)
                    .prefixes(&["si"])
                    .prefixed("huge"),
            )
            .unwrap_err();
        let expected = UnitError::ScaleOutOfRange {
            unit: "meter".into(),
        };
        assert!(errors_match(&actual, &expected));
        assert!(ureg.get("hugemeter").is_none());
        assert!(ureg.get("meter").is_none());
        assert!(ureg.base_unit(&length).is_none());
    }

    #[test]
    fn failed_add_leaves_registry_unchanged() {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let g = ureg
            .add_base(BaseDef::new("gram", "g", &mass).prefixes(&["si"]))
            .unwrap();
        let actual = ureg
            .add_base(
                BaseDef::new("gram", "g", &mass)
                    .prefixes(&["si"])
                    .prefixed("kilo"),
            )
            .unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "gram".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected));
        // No `kilogram` base was registered: gram is still the base of mass
        assert_eq!(ureg.base_unit(&mass), Some(g));
        // `kilogram` only resolves as the prefixed form of gram.
        assert_expands_to(&ureg, "kilogram", 1e3, "g");
    }
}

mod add_derived {
    use super::*;

    #[test]
    fn expands_to_its_definition() {
        let mut ureg = mks_registry();
        let Some(Unit::Delta(m)) = ureg.get("m") else {
            panic!("m is not in the mks registry")
        };
        let km = ureg
            .add_derived(DerivedDef::new("kilometer", "km", &m).scale(1e3))
            .unwrap();
        let (scale, base) = km.to_base().unwrap();
        assert_scale_close(scale, 1e3);
        assert_eq!(base, m);
    }

    #[test]
    fn allows_dimensionless_definition() {
        let dims = DimRegistry::new("test-reg");
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let percent = ureg
            .add_derived(DerivedDef::new("percent", "pct", &DeltaUnit::dimensionless()).scale(0.01))
            .unwrap();
        let (scale, base) = percent.to_base().unwrap();
        assert_scale_close(scale, 0.01);
        assert_eq!(base, DeltaUnit::dimensionless());
    }

    #[test]
    fn rejects_invalid_scale() {
        let dims = DimRegistry::new("test-reg");
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let cases = [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE / 2.0];
        for scale in cases {
            let actual = ureg
                .add_derived(
                    DerivedDef::new("invalid", "na", &DeltaUnit::dimensionless()).scale(scale),
                )
                .unwrap_err();
            let expected = UnitError::InvalidScale {
                name: "invalid".into(),
                registry: ureg.name().into(),
                scale,
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    #[test]
    fn rejects_scale_overflowing_definition() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let meter = ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let huge = ureg
            .add_derived(DerivedDef::new("huge", "huge", &meter).scale(1e200))
            .unwrap();
        let actual = ureg
            .add_derived(DerivedDef::new("huger", "huger", &huge).scale(1e200))
            .unwrap_err();
        let expected = UnitError::ScaleOutOfRange {
            unit: "huger".into(),
        };
        assert!(errors_match(&actual, &expected));
        assert!(ureg.get("huger").is_none());
    }

    #[test]
    fn rejects_definition_from_another_registry() {
        let mut ureg = mks_registry();
        let other = mks_registry();
        let Some(Unit::Delta(m)) = other.get("m") else {
            panic!("m is not in the mks registry")
        };
        let actual = ureg
            .add_derived(DerivedDef::new("distance", "dist", &m))
            .unwrap_err();
        let expected = UnitError::CrossRegistry {
            left: ureg.id(),
            right: other.id(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn defines_from_numeric_expression() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("minute", "min", "60 s"))
            .unwrap();
        assert_expands_to(&ureg, "min", 60.0, "s");
    }

    #[test]
    fn expression_factor_multiplies_scale() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("x", "X", "1000 m").scale(2.0))
            .unwrap();
        assert_expands_to(&ureg, "X", 2000.0, "m");
    }

    #[test]
    fn rejects_zero_or_overflowing_factor() {
        let mut ureg = mks_registry();
        let cases = [
            (DerivedDef::from_expr("x", "X", "0 m"), 0.0),
            (DerivedDef::from_expr("x", "X", "1e400 m"), f64::INFINITY),
            (
                DerivedDef::from_expr("x", "X", "1e200 * 1e200 m"),
                f64::INFINITY,
            ),
            (
                DerivedDef::from_expr("x", "X", "1e200 m").scale(1e200),
                f64::INFINITY,
            ),
        ];
        for (def, scale) in cases {
            let actual = ureg.add_derived(def).unwrap_err();
            let expected = UnitError::InvalidScale {
                name: "x".into(),
                registry: "test-ureg".into(),
                scale,
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }
    }
}

mod add_point {
    use super::*;

    #[test]
    fn returns_point_with_delta_and_offset() {
        let mut ureg = mks_registry();
        let Some(Unit::Delta(kelvin)) = ureg.get("K") else {
            panic!("K is not in the mks registry")
        };
        let celsius = ureg
            .add_point(PointDef::new("my_celsius", "Ce", &kelvin, 273.15))
            .unwrap();
        assert_eq!(celsius.name(), "my_celsius");
        assert_eq!(celsius.symbol(), "Ce");
        assert_eq!(celsius.delta(), &kelvin);
        assert_eq!(celsius.offset(), 273.15);
        assert_eq!(celsius.dimension(), kelvin.dimension());
    }

    #[test]
    fn rejects_non_finite_offset() {
        let dims = DimRegistry::new("test-reg");
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let cases = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        for offset in cases {
            let actual = ureg
                .add_point(PointDef::new(
                    "invalid",
                    "na",
                    &DeltaUnit::dimensionless(),
                    offset,
                ))
                .unwrap_err();
            let expected = UnitError::NonFiniteOffset {
                name: "invalid".into(),
                registry: ureg.name().into(),
                offset,
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    #[test]
    fn rejects_delta_from_another_registry() {
        let mut ureg = mks_registry();
        let other = mks_registry();
        let Some(Unit::Delta(m)) = other.get("m") else {
            panic!("m is not in the mks registry")
        };
        let actual = ureg
            .add_point(PointDef::new("distance", "dist", &m, 0.0))
            .unwrap_err();
        let expected = UnitError::CrossRegistry {
            left: ureg.id(),
            right: other.id(),
        };
        assert!(errors_match(&actual, &expected));
    }
}

mod aliases {
    use super::*;

    /// `meter`/`m` (alias `metre`), `kilogram`/`kg` from stem `gram`/`g` (alias `gramme`),
    /// and `angstrom`/`Ang` (alias U+212B, the angstrom sign).
    fn alias_registry() -> UnitRegistry {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mass = dims.add_base("mass", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let m = ureg
            .add_base(
                BaseDef::new("meter", "m", &length)
                    .prefixes(&["si"])
                    .alias("metre"),
            )
            .unwrap();
        ureg.add_base(
            BaseDef::new("gram", "g", &mass)
                .prefixes(&["si"])
                .alias("gramme")
                .prefixed("kilo"),
        )
        .unwrap();
        ureg.add_derived(
            DerivedDef::new("angstrom", "Ang", &m)
                .scale(1e-10)
                .alias("\u{212B}"),
        )
        .unwrap();
        ureg
    }

    #[test]
    fn alias_resolves_to_the_unit() {
        let ureg = alias_registry();
        assert_eq!(ureg.get("metre"), ureg.get("meter"));
    }

    #[test]
    fn alias_takes_prefixes() {
        let ureg = alias_registry();
        assert_eq!(ureg.parse("kilometre").unwrap(), ureg.parse("km").unwrap());
    }

    #[test]
    fn prefixed_base_alias_belongs_to_stem() {
        let ureg = alias_registry();
        assert_expands_to(&ureg, "gramme", 1e-3, "kg");
        assert_eq!(ureg.parse("kilogramme").unwrap(), ureg.parse("kg").unwrap());
    }

    #[test]
    fn alias_is_folded() {
        let ureg = alias_registry();
        let angstrom = ureg.get("angstrom");
        // Registered as U+212B (angstrom sign); typed as U+005C (Latin capital A with ring)
        assert_eq!(ureg.get("\u{212B}"), angstrom);
        assert_eq!(ureg.get("\u{C5}"), angstrom);
    }

    #[test]
    fn display_never_uses_alias() {
        let ureg = alias_registry();
        assert_eq!(ureg.parse("metre").unwrap().to_string(), "m");
        assert_eq!(ureg.parse("kilometre").unwrap().to_string(), "km");
    }

    /// A dimensionless unit `x`/`X` to hang aliases on.
    fn x_def() -> DerivedDef {
        DerivedDef::new("x", "X", &DeltaUnit::dimensionless())
    }

    fn duplicate(name: &str) -> UnitError {
        UnitError::DuplicateName {
            name: name.into(),
            registry: "test-ureg".into(),
        }
    }

    #[test]
    fn rejects_invalid_alias() {
        let mut ureg = alias_registry();
        let actual = ureg.add_derived(x_def().alias("bad name")).unwrap_err();
        let expected = UnitError::InvalidName {
            name: "bad name".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_taken_alias() {
        let mut ureg = alias_registry();
        let meter = ureg.get("m");
        let cases = ["m", "meter", "metre"]; // a symbol, a name, an alias
        for alias in cases {
            let actual = ureg.add_derived(x_def().alias(alias)).unwrap_err();
            assert!(
                errors_match(&actual, &duplicate(alias)),
                "{alias}: {actual:?}"
            );
        }
        assert_eq!(ureg.get("m"), meter);
    }

    #[test]
    fn rejects_prefix_name_alias() {
        let mut ureg = alias_registry();
        let actual = ureg.add_derived(x_def().alias("kilo")).unwrap_err();
        assert!(errors_match(&actual, &duplicate("kilo")), "{actual:?}");
    }

    #[test]
    fn rejects_alias_repeated_in_definition() {
        let mut ureg = alias_registry();
        let cases = [
            (x_def().alias("y").alias("y"), "y"),
            (x_def().alias("x"), "x"), // its own name
            (x_def().alias("X"), "X"), // its own symbol
        ];
        for (def, alias) in cases {
            let actual = ureg.add_derived(def).unwrap_err();
            assert!(
                errors_match(&actual, &duplicate(alias)),
                "{alias}: {actual:?}"
            );
        }
    }

    #[test]
    fn rejects_folded_duplicate_alias() {
        let mut ureg = alias_registry();
        // Against the registry: the angstrom alias U+212B folds to U+00C5.
        let actual = ureg.add_derived(x_def().alias("\u{C5}")).unwrap_err();
        assert!(errors_match(&actual, &duplicate("\u{C5}")), "{actual:?}");
        // Within the definition: micro sign U+00B5 and Greek mu U+03BC fold together.
        let actual = ureg
            .add_derived(x_def().alias("\u{B5}x").alias("\u{3BC}x"))
            .unwrap_err();
        assert!(errors_match(&actual, &duplicate("\u{3BC}x")), "{actual:?}");
    }

    #[test]
    fn failed_alias_leaves_registry_unchanged() {
        let mut ureg = alias_registry();
        ureg.add_derived(x_def().alias("fine").alias("m"))
            .unwrap_err();
        for ident in ["x", "X", "fine"] {
            assert!(ureg.get(ident).is_none(), "{ident}");
        }
    }

    #[test]
    fn rejects_stem_alias_naming_the_prefixed_base() {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        for alias in ["kilogram", "kg"] {
            let def = BaseDef::new("gram", "g", &mass)
                .prefixes(&["si"])
                .alias(alias)
                .prefixed("kilo");
            let actual = ureg.add_base(def).unwrap_err();
            assert!(
                errors_match(&actual, &duplicate(alias)),
                "{alias}: {actual:?}"
            );
        }
        assert!(ureg.base_unit(&mass).is_none());
        assert!(ureg.get("gram").is_none());
    }
}

mod get {
    use super::*;

    #[test]
    fn finds_by_name_and_by_symbol() {
        let ureg = mks_registry();
        let meter = ureg.get("meter");
        assert!(meter.is_some());
        assert_eq!(meter, ureg.get("m"));
    }

    #[test]
    fn kelvin_sign_finds_kelvin() {
        let ureg = mks_registry();
        let kelvin = ureg.get("K");
        assert!(kelvin.is_some());
        assert_eq!(ureg.get("\u{212A}"), kelvin);
    }

    #[test]
    fn display_keeps_symbol_as_written() {
        let mut dims = DimRegistry::new("test-reg");
        let resistance = dims.add_base("resistance", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("ohm", "\u{2126}", &resistance))
            .unwrap();
        let ohm = ureg.get("\u{3A9}").unwrap();
        assert_eq!(ohm.to_string(), "\u{2126}");
    }

    #[test]
    fn returns_point_units() {
        let ureg = mks_registry();
        assert!(matches!(ureg.get("degC"), Some(Unit::Point(_))));
    }

    #[test]
    fn none_for_unknown() {
        let ureg = mks_registry();
        assert!(ureg.get("unknown").is_none());
    }
}

mod systems {
    use super::*;
    use crate::System;
    use crate::test_utils::parse_delta;

    /// A registry with base units `m`, `kg` and `s`, the prefixes kilo and centi, and the
    /// derived units `N`, `dyn` and `ft`.
    fn registry() -> UnitRegistry {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mass = dims.add_base("mass", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
        ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
            .unwrap();
        ureg.add_base(
            BaseDef::new("gram", "g", &mass)
                .prefixes(&["si"])
                .prefixed("kilo"),
        )
        .unwrap();
        ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
        for (name, symbol, definition) in [
            ("newton", "N", "kg m / s^2"),
            ("dyne", "dyn", "1e-5 N"),
            ("foot", "ft", "0.3048 m"),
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
            .preferred(&parse_delta(ureg, "dyn"))
    }

    #[test]
    fn finds_an_added_system_by_name() {
        let mut ureg = registry();
        ureg.add_system(cgs(&ureg)).unwrap();
        assert_eq!(ureg.system("CGS").unwrap().units().len(), 2);
        assert!(ureg.system("SI").is_none());
    }

    #[test]
    fn has_no_default_until_one_is_set() {
        let mut ureg = registry();
        ureg.add_system(cgs(&ureg)).unwrap();
        assert!(ureg.default_system().is_none());
        ureg.set_default_system("CGS").unwrap();
        assert_eq!(ureg.default_system().unwrap().name(), "CGS");
    }

    #[test]
    fn rejects_unknown_default() {
        let mut ureg = registry();
        let actual = ureg.set_default_system("SI").unwrap_err();
        let expected = UnitError::UnknownSystem {
            name: "SI".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_duplicate_name() {
        let mut ureg = registry();
        ureg.add_system(cgs(&ureg)).unwrap();
        let actual = ureg.add_system(System::new("CGS")).unwrap_err();
        let expected = UnitError::DuplicateName {
            name: "CGS".into(),
            registry: "test-ureg".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_unit_of_a_dimension_that_is_not_irreducible() {
        let mut ureg = registry();
        let system = System::new("odd").unit(&parse_delta(&ureg, "m/s"));
        let actual = ureg.add_system(system).unwrap_err();
        let expected = UnitError::InvalidSystemUnit {
            system: "odd".into(),
            unit: "m/s".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_two_units_for_one_axis() {
        let mut ureg = registry();
        let system = System::new("odd")
            .unit(&parse_delta(&ureg, "cm"))
            .unit(&parse_delta(&ureg, "ft"));
        let actual = ureg.add_system(system).unwrap_err();
        let expected = UnitError::DuplicateSystemUnit {
            system: "odd".into(),
            unit: "ft".into(),
            existing: "cm".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_two_preferred_units_for_one_dimension() {
        let mut ureg = registry();
        let system = System::new("odd")
            .preferred(&parse_delta(&ureg, "N"))
            .preferred(&parse_delta(&ureg, "dyn"));
        let actual = ureg.add_system(system).unwrap_err();
        let expected = UnitError::DuplicateSystemUnit {
            system: "odd".into(),
            unit: "dyn".into(),
            existing: "N".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn rejects_unit_from_another_registry() {
        let mut ureg = registry();
        let other = registry();
        let system = System::new("CGS").unit(&parse_delta(&other, "cm"));
        let actual = ureg.add_system(system).unwrap_err();
        assert!(
            matches!(actual, UnitError::CrossRegistry { .. }),
            "{actual:?}"
        );
    }

    #[test]
    fn blocks_removing_a_unit_a_system_uses() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
        ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
            .unwrap();
        let system = System::new("CGS").unit(&parse_delta(&ureg, "cm"));
        ureg.add_system(system).unwrap();
        let actual = ureg.remove("m").unwrap_err();
        let expected = UnitError::RemovalBlocked {
            name: "meter".into(),
            dependents: vec!["system CGS".into()],
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }
}

mod base_unit {
    use super::*;

    #[test]
    fn of_an_axis_added_by_a_compound_base_is_that_base_over_its_other_factors() {
        let ForceFixture {
            mut ureg,
            mass,
            force,
            ..
        } = force_fixture();
        ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
        let unit = ureg.base_unit(&mass).unwrap();
        assert_eq!(unit.dimension(), &mass);
        assert_eq!(unit, crate::test_utils::parse_delta(&ureg, "N s^2 / m"));
    }
}

mod shared_dims {
    use super::*;

    #[test]
    fn shares_a_dimension_registry_given_as_an_arc() {
        let mut dims = DimRegistry::new("test-reg");
        dims.add_base("length", None).unwrap();
        let dims = Arc::new(dims);
        let mut ureg = UnitRegistry::new("test-ureg", Arc::clone(&dims));
        assert!(Arc::ptr_eq(&dims, ureg.shared_dims()));
        // A dimension taken from the shared handle belongs to the units' registry.
        let length = dims.get("length").unwrap();
        assert!(ureg.add_base(BaseDef::new("meter", "m", &length)).is_ok());
    }
}

mod base_units {
    use super::*;

    #[test]
    fn lists_every_base_once() {
        let ureg = mks_registry();
        let bases: HashSet<DeltaUnit> = ureg.base_units().collect();
        let Some(Unit::Delta(kg)) = ureg.get("kg") else {
            panic!("kg not in registry")
        };
        let Some(Unit::Delta(m)) = ureg.get("m") else {
            panic!("m not in registry")
        };
        let Some(Unit::Delta(s)) = ureg.get("s") else {
            panic!("s not in registry")
        };
        let Some(Unit::Delta(kelvin)) = ureg.get("K") else {
            panic!("kelvin not in registry")
        };
        let Some(Unit::Delta(rad)) = ureg.get("rad") else {
            panic!("rad not in registry")
        };
        assert_eq!(bases, HashSet::from([kg, m, s, kelvin, rad]));
        assert_eq!(ureg.base_units().count(), 5);
    }

    #[test]
    fn base_unit_finds_by_dimension_and_alias() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        dims.add_alias("distance", "length").unwrap();
        let distance = dims.get("distance").unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let m = ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        assert_eq!(ureg.base_unit(&length), Some(m.clone()));
        assert_eq!(ureg.base_unit(&distance), Some(m.clone()));
        assert!(ureg.base_unit(&time).is_none());
    }
}

mod resolve {
    use super::*;

    #[test]
    fn prefixed_units_expand_to_base_units() {
        let ureg = mks_registry();
        let cases = [
            ("km", 1e3, "m"),        // prefix symbol + stem symbol
            ("kilometer", 1e3, "m"), // prefix name + stem name
            ("cm", 1e-2, "m"),
            ("mg", 1e-6, "kg"),        // stem of a prefixed base
            ("kJ", 1e3, "kg*m^2/s^2"), // derived stem
            ("km/s", 1e3, "m/s"),      // inside a compound
        ];
        for (expr, scale, base) in cases {
            assert_expands_to(&ureg, expr, scale, base);
        }
    }

    #[test]
    fn prefixed_units_are_interned() {
        let ureg = mks_registry();
        assert_eq!(ureg.parse("km").unwrap(), ureg.parse("km").unwrap());
        assert_eq!(ureg.parse("km").unwrap(), ureg.get("km").unwrap());
        assert_eq!(ureg.parse("km").unwrap(), ureg.parse("kmeter").unwrap());
        assert_eq!(ureg.parse("km").unwrap(), ureg.parse("kilom").unwrap());
    }

    #[test]
    fn prefix_and_stem_of_a_prefixed_base_is_the_base() {
        let ureg = mks_registry();
        assert_eq!(ureg.get("kgram").unwrap(), ureg.get("kg").unwrap());
    }

    #[test]
    fn exact_name_wins_over_prefix_split() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("milli", "m", 1e-3, "si").unwrap();
        let min = ureg
            .add_base(BaseDef::new("minute", "min", &time).prefixes(&["si"]))
            .unwrap();
        ureg.add_base(BaseDef::new("inch", "in", &length).prefixes(&["si"]))
            .unwrap();
        assert_eq!(ureg.parse("min").unwrap(), Unit::Delta(min));
    }

    #[test]
    fn longest_prefix_wins() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("deci", "d", 0.1, "si").unwrap();
        ureg.add_prefix("deca", "da", 10.0, "si").unwrap();
        ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
            .unwrap();
        ureg.add_base(BaseDef::new("am", "am", &time).prefixes(&["si"]))
            .unwrap();
        assert_expands_to(&ureg, "dam", 10.0, "m");
    }

    #[test]
    fn prefers_a_valid_split_over_a_non_prefixable_one() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let time = dims.add_base("time", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("deci", "d", 0.1, "si").unwrap();
        ureg.add_prefix("deca", "da", 10.0, "si").unwrap();
        // we make meter non prefixable
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        ureg.add_base(BaseDef::new("am", "am", &time).prefixes(&["si"]))
            .unwrap();
        assert_expands_to(&ureg, "dam", 0.1, "am");
    }

    #[test]
    fn parses_multibyte_prefix_and_stem() {
        let mut ureg = mks_registry();
        let Unit::Delta(m) = ureg.get("m").unwrap() else {
            panic!("m not a delta unit")
        };
        ureg.add_prefix("micro", "µ", 1e-6, "si").unwrap();
        ureg.add_derived(
            DerivedDef::new("angstrom", "Å", &m)
                .scale(1e-10)
                .prefixes(&["si"]),
        )
        .unwrap();
        assert_expands_to(&ureg, "µm", 1e-6, "m");
        assert_expands_to(&ureg, "µÅ", 1e-16, "m");
    }

    #[test]
    fn micro_sign_and_mu_find_the_same_prefix() {
        let cases = ["\u{B5}", "\u{3BC}"];
        for registered in cases {
            let mut ureg = mks_registry();
            ureg.add_prefix("micro", registered, 1e-6, "si").unwrap();
            let micro_sign = ureg.parse("\u{B5}m").unwrap();
            let mu = ureg.parse("\u{3BC}m").unwrap();
            assert_eq!(
                micro_sign,
                mu,
                "prefix registered as {}",
                registered.escape_unicode()
            );
            assert_expands_to(&ureg, "\u{B5}m", 1e-6, "m");
        }
    }

    #[test]
    fn accepts_symbol_only_names() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::new("percent", "%", &DeltaUnit::dimensionless()).scale(0.01))
            .unwrap();
        assert_eq!(ureg.parse("%").unwrap(), ureg.parse("percent").unwrap());
    }

    #[test]
    fn rejects_prefix_on_non_prefixable_unit() {
        let ureg = mks_registry();
        let cases = [
            ("kkg", "kilogram"),
            ("kdegC", "degree_Celsius"),
            ("kdelta_degF", "delta_deg_Fahrenheit"),
        ];
        for (expr, stem) in cases {
            let actual = ureg.parse(expr).unwrap_err();
            let expected = UnitError::NotPrefixable {
                name: stem.into(),
                registry: ureg.name().into(),
            };
            assert!(errors_match(&actual, &expected), "{expr}: {actual:?}");
        }
    }

    #[test]
    fn rejects_unknown_prefix_or_stem() {
        let ureg = mks_registry();
        let cases = ["xm", "kfoo"];
        for expr in cases {
            let actual = ureg.parse(expr).unwrap_err();
            let expected = UnitError::UnknownUnit {
                name: expr.into(),
                registry: ureg.name().into(),
            };
            assert!(errors_match(&actual, &expected), "{expr}: {actual:?}");
        }
    }

    #[test]
    fn rejects_prefix_overflowing_stem_scale() {
        let mut ureg = mks_registry();
        ureg.add_prefix("quetta", "Q", 1e30, "si").unwrap();
        let Some(Unit::Delta(m)) = ureg.get("m") else {
            panic!("meter is not a delta unit");
        };
        ureg.add_derived(
            DerivedDef::new("giant", "gnt", &m)
                .scale(1e300)
                .prefixes(&["si"]),
        )
        .unwrap();
        let actual = ureg.parse("Qgnt").unwrap_err();
        let expected = UnitError::ScaleOutOfRange {
            unit: "quettagiant".into(),
        };
        assert!(errors_match(&actual, &expected));
        assert!(ureg.parse("gnt").is_ok());
    }

    #[test]
    fn defines_from_expression() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("newton", "N", "kg*m/s^2").prefixes(&["si"]))
            .unwrap();
        assert_expands_to(&ureg, "N", 1.0, "kg*m/s^2");
    }

    #[test]
    fn accepts_prefixed_units() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("x", "X", "kJ/kg"))
            .unwrap();
        assert_expands_to(&ureg, "X", 1e3, "m^2/s^2");
    }

    #[test]
    fn rejects_point_definition() {
        let mut ureg = mks_registry();
        let actual = ureg
            .add_derived(DerivedDef::from_expr("x", "X", "degC").prefixes(&["si"]))
            .unwrap_err();
        let expected = UnitError::NotComposable {
            name: "degree_Celsius".into(),
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn propagates_parse_and_unknown_unit_errors() {
        let mut ureg = mks_registry();
        assert!(matches!(
            ureg.add_derived(DerivedDef::from_expr("x", "X", "m*").prefixes(&["si"]))
                .unwrap_err(),
            UnitError::Parse { .. }
        ));
        assert!(matches!(
            ureg.add_derived(DerivedDef::from_expr("x", "X", "parsec").prefixes(&["si"]))
                .unwrap_err(),
            UnitError::UnknownUnit { .. }
        ));
    }
}

mod remove {
    use super::*;

    fn dependents_of(ureg: &UnitRegistry, name: &str) -> Vec<String> {
        let Some(Entry::Delta(atom)) = ureg.find_entry(name) else {
            panic!("{name} is not a registered delta unit");
        };
        ureg.dependents(atom)
    }

    #[test]
    fn base_dependents_are_sorted() {
        let ureg = mks_registry();
        assert_eq!(
            dependents_of(&ureg, "K"),
            [
                "degree_Celsius",
                "degree_Fahrenheit",
                "delta_deg_Fahrenheit"
            ]
        );
    }

    #[test]
    fn prefixed_base_has_its_stem_as_dependent() {
        let ureg = mks_registry();
        assert_eq!(dependents_of(&ureg, "kg"), ["gram", "joule"]);
    }

    #[test]
    fn definition_atoms_are_not_dependents() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("minute", "min", "60 s"))
            .unwrap();
        ureg.add_derived(DerivedDef::from_expr("hr", "hr", "60 min"))
            .unwrap();
        assert!(dependents_of(&ureg, "min").is_empty());
    }

    #[test]
    fn point_on_prefixed_unit_depends_on_the_base() {
        let mut ureg = mks_registry();
        let Unit::Delta(km) = ureg.parse("km").unwrap() else {
            panic!("km is not a registered delta");
        };
        ureg.add_point(PointDef::new("x", "X", &km, 0.0)).unwrap();
        assert!(dependents_of(&ureg, "m").contains(&"x".to_string()));
    }

    #[test]
    fn unused_base_has_no_dependents() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length", None).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        assert!(dependents_of(&ureg, "m").is_empty());
    }

    #[test]
    fn unknown_identifier_is_none() {
        let mut ureg = mks_registry();
        assert!(ureg.remove("parsec").is_ok_and(|r| r.is_none()));
        assert!(ureg.remove("km").is_ok_and(|r| r.is_none()));
        assert!(ureg.parse("km").is_ok());
    }

    #[test]
    fn removes_unit_with_symbol_and_aliases() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("liter", "L", "1e-3 m^3").alias("litre"))
            .unwrap();
        let liter = ureg.get("L");
        assert!(liter.is_some());
        let removed = ureg.remove("litre").unwrap();
        assert_eq!(liter, removed);
        assert!(ureg.get("liter").is_none());
        assert!(ureg.get("L").is_none());
        assert!(ureg.get("litre").is_none());
    }

    #[test]
    fn blocked_by_dependents() {
        let mut ureg = mks_registry();
        let actual = ureg.remove("m").unwrap_err();
        let expected = UnitError::RemovalBlocked {
            name: "meter".into(),
            dependents: vec!["joule".into()],
        };
        assert!(errors_match(&actual, &expected))
    }

    #[test]
    fn removing_dependents_first_unblocks() {
        let mut ureg = mks_registry();
        ureg.remove("joule").unwrap();
        ureg.remove("m").unwrap();
        let length = ureg.dims().get("length").unwrap();
        assert!(ureg.base_unit(&length).is_none());
    }

    #[test]
    fn removing_stem_prunes_prefixed_seed() {
        let mut ureg = mks_registry();
        ureg.remove("g").unwrap();
        assert!(ureg.get("g").is_none());
        assert!(ureg.get("mg").is_none());
        assert!(ureg.get("kg").is_some());
    }

    #[test]
    fn removes_point_unit() {
        let mut ureg = mks_registry();
        let celsius = ureg.remove("degC").unwrap();
        assert!(matches!(celsius, Some(Unit::Point(_))));
        assert!(ureg.get("degC").is_none());
    }

    #[test]
    fn readded_unit_is_a_different_unit() {
        let mut ureg = mks_registry();
        let liter = || DerivedDef::from_expr("liter", "L", "1e-3 m^3");
        ureg.add_derived(liter()).unwrap();
        let old = ureg.get("L").unwrap();
        ureg.remove("L").unwrap();
        ureg.add_derived(liter()).unwrap();
        let new = ureg.get("L").unwrap();
        assert_ne!(old, new);
        let cubic_meter = ureg.parse("m^3").unwrap();
        assert_close(old.converter_to(&cubic_meter).unwrap().apply(1.0), 1e-3);
    }

    #[test]
    fn removing_stem_prunes_interned_prefixed_atoms() {
        let mut ureg = mks_registry();
        ureg.parse("kJ").unwrap(); // interns `(joule, kilo)`
        let Some(Entry::Delta(joule)) = ureg.find_entry("J") else {
            panic!("J is not a registered delta unit");
        };
        let joule_id = joule.id;
        ureg.remove("J").unwrap();
        assert!(
            !ureg
                .prefixed_read()
                .keys()
                .any(|(stem, _)| *stem == joule_id)
        );
    }

    #[test]
    fn is_blocked_by_a_compound_base_over_its_axis() {
        let ForceFixture {
            mut ureg, force, ..
        } = force_fixture();
        ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
        let actual = ureg.remove("m").unwrap_err();
        let expected = UnitError::RemovalBlocked {
            name: "meter".into(),
            dependents: vec!["newton".into()],
        };
        assert!(errors_match(&actual, &expected));
    }

    #[test]
    fn frees_the_axis_of_a_compound_base() {
        let ForceFixture {
            mut ureg, force, ..
        } = force_fixture();
        ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
        ureg.remove("N").unwrap();
        let pound_force = BaseDef::new("pound_force", "lbf", &force);
        assert!(ureg.add_base(pound_force).is_ok());
    }
}

#[cfg(feature = "toml")]
mod from_toml_file {
    use super::*;
    use std::io::Write;

    /// A dimension registry with `length`.
    fn dims() -> DimRegistry {
        let mut dims = DimRegistry::new("test-reg");
        dims.add_base("length", None).unwrap();
        dims
    }

    #[test]
    fn builds_registry_from_existing_file() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(
            br#"schema = 1

                [registry]
                name = "test-ureg"
                version = "0.1.0"

                [base]
                meter = { symbol = "m", dimension = "length" }

                [derived]
                foot = { symbol = "ft", definition = "0.3048 m" }
                "#,
        )
        .unwrap();
        let ureg = UnitRegistry::from_toml_file(file.path(), dims()).unwrap();
        assert_eq!(ureg.name(), "test-ureg");
        assert_expands_to(&ureg, "ft", 0.3048, "m");
    }

    #[test]
    fn reports_missing_file_with_its_path() {
        let path = std::env::temp_dir().join("inchworm-nonexistent.toml");
        let Err(UnitError::DefinitionFile(message)) = UnitRegistry::from_toml_file(&path, dims())
        else {
            panic!("expected a DefinitionFile error");
        };
        assert!(message.contains(&path.display().to_string()), "{message}");
    }
}

mod properties {
    use super::*;
    use crate::parse::is_valid_ident;
    use crate::test_utils::exponent;
    use proptest::prelude::*;

    /// Candidate unit symbols: broad Unicode (no control, format, unassigned or
    /// private-use characters), or a short mix of characters that are interesting
    /// to the lexer, valid and invalid alike.
    fn symbol() -> impl Strategy<Value = String> {
        prop_oneof![
            "\\PC{1,8}",
            "[a-zA-Z0-9_.,;'\"%\u{B0}\u{B7}\u{D7}\u{B2}\u{207B}\u{B5}\u{3BC}\u{2126}\u{212A}\u{2103}]{1,6}",
        ]
    }

    /// Parser inputs: arbitrary strings, or strings over the grammar's own
    /// alphabet, which reach deeper into the parser than random Unicode.
    fn input() -> impl Strategy<Value = String> {
        prop_oneof![
            any::<String>(),
            "[mskgKJ()*/^\u{B7}\u{D7}\u{207B}\u{B2}\u{B3}0-9. \u{B5}-]{0,12}",
        ]
    }

    proptest! {
        #[test]
        fn registered_symbol_round_trips(symbol in symbol(), e in exponent()) {
            prop_assume!(is_valid_ident(&symbol));
            let mut dims = DimRegistry::new("test-reg");
            let dimension = dims.add_base("dimension", None).unwrap();
            let mut ureg = UnitRegistry::new("test-ureg", dims);
            let unit = ureg.add_base(BaseDef::new("unit", &symbol, &dimension)).unwrap();
            prop_assert_eq!(ureg.parse(&symbol).unwrap(), Unit::Delta(unit.clone()));
            let powered = unit.try_pow(e).unwrap();
            let plain = powered.to_string();
            let pretty = format!("{powered:#}");
            prop_assert_eq!(ureg.parse(&plain).unwrap(), Unit::Delta(powered.clone()));
            prop_assert_eq!(ureg.parse(&pretty).unwrap(), Unit::Delta(powered));
        }

        #[test]
        fn parse_never_panics(s in input()) {
            let _ = mks_registry().parse(&s);
        }
    }
}
