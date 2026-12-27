use super::*;
use crate::test_utils::{
    assert_close, assert_expands_to, assert_factor_close, errors_match, mks_registry, parse_delta,
};
use crate::{BaseDef, DerivedDef, PointDef, ScaleDef};

/// An empty registry `test-ureg`, on dimensions `test-reg` with the base dimension `length`.
fn length_registry() -> (UnitRegistry, Dimension) {
    let mut dims = DimRegistry::new("test-reg");
    let length = dims.add_base("length").unwrap();
    let ureg = UnitRegistry::new("test-ureg", dims);
    (ureg, length)
}

/// The [`UnitError::DuplicateName`] for `name` in `test-ureg`.
fn duplicate(name: &str) -> UnitError {
    UnitError::DuplicateName {
        name: name.into(),
        registry: "test-ureg".into(),
    }
}

/// Asserts that `result` fails with `expected`, compared with [`errors_match`].
#[track_caller]
fn assert_fails<T>(result: Result<T, UnitError>, expected: &UnitError) {
    match result {
        Ok(_) => panic!("result is ok while expecting error {expected:?}"),
        Err(actual) => assert!(
            errors_match(&actual, expected),
            "got err: {actual:?}\nexpected: {expected:?}"
        ),
    }
}

/// [`mks_registry`] plus `foot`/`ft` and three scales: the root `altitude`/`alt` in `m`,
/// `above_airfield`/`aal` in `ft` with its zero at 250 on `altitude`, and the unrelated root
/// `road_position`/`pos` in `m`.
fn scales_registry() -> UnitRegistry {
    let mut ureg = mks_registry();
    let m = parse_delta(&ureg, "m");
    let ft = ureg
        .add_derived(DerivedDef::new("foot", "ft", &m).factor(0.3048))
        .unwrap();
    let altitude = ureg
        .add_scale(ScaleDef::root("altitude", "alt", &m))
        .unwrap();
    ureg.add_scale(ScaleDef::new(
        "above_airfield",
        "aal",
        &ft,
        &altitude,
        250.0,
    ))
    .unwrap();
    ureg.add_scale(ScaleDef::root("road_position", "pos", &m))
        .unwrap();
    ureg
}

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
            let result = ureg.add_prefix("x", "x", factor, "si");
            let expected = UnitError::InvalidFactor {
                name: "x".into(),
                registry: "test-ureg".into(),
                factor,
            };
            assert_fails(result, &expected);
        }
    }

    #[test]
    fn rejects_duplicate_name() {
        let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        assert_fails(ureg.add_prefix("kilo", "K", 1e3, "si"), &duplicate("kilo"));
    }

    #[test]
    fn rejects_duplicate_symbol() {
        let mut ureg = UnitRegistry::new("test-ureg", DimRegistry::new("test-reg"));
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        assert_fails(ureg.add_prefix("kilo2", "k", 1e3, "si"), &duplicate("k"));
    }

    #[test]
    fn rejects_name_equal_to_a_unit_name() {
        let (mut ureg, length) = length_registry();
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let result = ureg.add_prefix("meter", "mt", 2.0, "si");
        let expected = duplicate("meter");
        assert_fails(result, &expected);
    }

    #[test]
    fn allows_symbol_equal_to_a_unit_symbol() {
        let (mut ureg, length) = length_registry();
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        assert!(ureg.add_prefix("milli", "m", 1e-3, "si").is_ok());
    }
}

/// A registry with base units `m` and `s`, and the dimension `force` (`mass * length / time^2`),
/// whose base unit would add the axis `mass`.
fn force_registry() -> (UnitRegistry, Dimension) {
    let mut dims = DimRegistry::new("test-reg");
    let length = dims.add_base("length").unwrap();
    dims.add_base("mass").unwrap();
    let time = dims.add_base("time").unwrap();
    let force = dims
        .add_derived_expr("force", "mass * length / time^2")
        .unwrap();
    let mut ureg = UnitRegistry::new("test-ureg", dims);
    ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
    ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
    (ureg, force)
}

mod add_base {
    use super::*;

    #[test]
    fn returns_unit_with_the_given_dimension() {
        let (mut ureg, length) = length_registry();
        let meter = ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        assert_eq!(meter.dimension(), &length);
    }

    #[test]
    fn rejects_duplicate_name() {
        let (mut ureg, length) = length_registry();
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let result = ureg.add_base(BaseDef::new("meter", "M", &length));
        let expected = duplicate("meter");
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_name_equal_to_a_prefix_name() {
        let (mut ureg, length) = length_registry();
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let result = ureg.add_base(BaseDef::new("kilo", "kl", &length));
        let expected = duplicate("kilo");
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_duplicate_symbol() {
        let (mut ureg, length) = length_registry();
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let result = ureg.add_base(BaseDef::new("distance", "m", &length));
        let expected = duplicate("m");
        assert_fails(result, &expected);
    }

    #[test]
    fn allows_symbol_equal_to_a_prefix_symbol() {
        let (mut ureg, length) = length_registry();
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
        let another_length = another_dims.add_base("length").unwrap();
        let result = ureg.add_base(BaseDef::new("meter", "m", &another_length));
        let expected = UnitError::Dimension(DimensionError::CrossRegistry {
            left: dims_id,
            right: another_dims.id(),
        });
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_reducible_dimension() {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length").unwrap();
        let time = dims.add_base("time").unwrap();
        let velocity = length.try_div(&time).unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let result = ureg.add_base(BaseDef::new("miles_per_hour", "mph", &velocity));
        let expected = UnitError::InvalidBaseDimension {
            name: "miles_per_hour".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_second_base_for_a_dimension() {
        let (mut ureg, length) = length_registry();
        ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let result = ureg.add_base(BaseDef::new("foot", "ft", &length));
        let expected = UnitError::DuplicateBase {
            name: "foot".into(),
            existing: "meter".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }

    /// A registry with prefixes `kilo` (family `multiple`) and `milli` (family
    /// `submultiple`), and `gram` registered as `kilogram` taking `families`.
    fn gram_registry(families: &[&str]) -> Result<UnitRegistry, UnitError> {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass").unwrap();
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
        let result = ureg.parse("mg");
        let expected = UnitError::PrefixNotAccepted {
            prefix: "milli".into(),
            family: "submultiple".into(),
            unit: "gram".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
        // The base itself is registered directly, so it still resolves.
        assert_expands_to(&ureg, "kg", 1.0, "kg");
    }

    #[test]
    fn prefixed_base_must_take_its_own_prefix_family() {
        let result = gram_registry(&["submultiple"]);
        let expected = UnitError::PrefixNotAccepted {
            prefix: "kilo".into(),
            family: "multiple".into(),
            unit: "gram".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_unknown_prefix_family() {
        let (mut ureg, length) = length_registry();
        ureg.add_prefix("kilo", "k", 1e3, "multiple").unwrap();
        let result = ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["multple"]));
        let expected = UnitError::UnknownPrefixFamily {
            family: "multple".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }
}

mod add_prefixed_base {
    use super::*;

    #[test]
    fn registers_base_and_stem() {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass").unwrap();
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
        let (factor, base) = g.to_base().unwrap();
        assert_factor_close(factor, 1e-3);
        assert_eq!(base, kg);
    }

    #[test]
    fn cgs_centimeter_is_the_base() {
        let (mut ureg, length) = length_registry();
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
        let (factor, base) = m.to_base().unwrap();
        assert_factor_close(factor, 100.0);
        assert_eq!(base, cm);
    }

    #[test]
    fn rejects_unknown_prefix() {
        let (mut ureg, length) = length_registry();
        let result = ureg.add_base(
            BaseDef::new("meter", "m", &length)
                .prefixes(&["si"])
                .prefixed("2"),
        );
        let expected = UnitError::UnknownPrefix {
            name: "2".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_prefix_whose_reciprocal_underflows() {
        let (mut ureg, length) = length_registry();
        ureg.add_prefix("huge", "H", 1e308, "si").unwrap();
        let result = ureg.add_base(
            BaseDef::new("meter", "m", &length)
                .prefixes(&["si"])
                .prefixed("huge"),
        );
        let expected = UnitError::NumericalFactorOutOfRange {
            unit: "meter".into(),
        };
        assert_fails(result, &expected);
        assert!(ureg.get("hugemeter").is_none());
        assert!(ureg.get("meter").is_none());
        assert!(ureg.base_unit(&length).is_none());
    }

    #[test]
    fn failed_add_leaves_registry_unchanged() {
        let mut dims = DimRegistry::new("test-reg");
        let mass = dims.add_base("mass").unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        let g = ureg
            .add_base(BaseDef::new("gram", "g", &mass).prefixes(&["si"]))
            .unwrap();
        let result = ureg.add_base(
            BaseDef::new("gram", "g", &mass)
                .prefixes(&["si"])
                .prefixed("kilo"),
        );
        let expected = duplicate("gram");
        assert_fails(result, &expected);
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
            .add_derived(DerivedDef::new("kilometer", "km", &m).factor(1e3))
            .unwrap();
        let (factor, base) = km.to_base().unwrap();
        assert_factor_close(factor, 1e3);
        assert_eq!(base, m);
    }

    #[test]
    fn allows_dimensionless_definition() {
        let dims = DimRegistry::new("test-reg");
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let percent = ureg
            .add_derived(
                DerivedDef::new("percent", "pct", &DeltaUnit::dimensionless()).factor(0.01),
            )
            .unwrap();
        let (factor, base) = percent.to_base().unwrap();
        assert_factor_close(factor, 0.01);
        assert_eq!(base, DeltaUnit::dimensionless());
    }

    #[test]
    fn rejects_invalid_factor() {
        let dims = DimRegistry::new("test-reg");
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        let cases = [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE / 2.0];
        for factor in cases {
            let result = ureg.add_derived(
                DerivedDef::new("invalid", "na", &DeltaUnit::dimensionless()).factor(factor),
            );
            let expected = UnitError::InvalidFactor {
                name: "invalid".into(),
                registry: "test-ureg".into(),
                factor,
            };
            assert_fails(result, &expected);
        }
    }

    #[test]
    fn rejects_factor_overflowing_definition() {
        let (mut ureg, length) = length_registry();
        let meter = ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
        let huge = ureg
            .add_derived(DerivedDef::new("huge", "huge", &meter).factor(1e200))
            .unwrap();
        let result = ureg.add_derived(DerivedDef::new("huger", "huger", &huge).factor(1e200));
        let expected = UnitError::NumericalFactorOutOfRange {
            unit: "huger".into(),
        };
        assert_fails(result, &expected);
        assert!(ureg.get("huger").is_none());
    }

    #[test]
    fn rejects_definition_from_another_registry() {
        let mut ureg = mks_registry();
        let other = mks_registry();
        let Some(Unit::Delta(m)) = other.get("m") else {
            panic!("m is not in the mks registry")
        };
        let result = ureg.add_derived(DerivedDef::new("distance", "dist", &m));
        let expected = UnitError::CrossRegistry {
            left: ureg.id(),
            right: other.id(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn defines_from_numeric_expression() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("minute", "min", "60 s"))
            .unwrap();
        assert_expands_to(&ureg, "min", 60.0, "s");
    }

    #[test]
    fn expression_numerical_factor_multiplies_factor() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::from_expr("x", "X", "1000 m").factor(2.0))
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
                DerivedDef::from_expr("x", "X", "1e200 m").factor(1e200),
                f64::INFINITY,
            ),
        ];
        for (def, factor) in cases {
            let result = ureg.add_derived(def);
            let expected = UnitError::InvalidFactor {
                name: "x".into(),
                registry: "test-ureg".into(),
                factor,
            };
            assert_fails(result, &expected);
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
            let result = ureg.add_point(PointDef::new(
                "invalid",
                "na",
                &DeltaUnit::dimensionless(),
                offset,
            ));
            let expected = UnitError::NonFiniteOffset {
                name: "invalid".into(),
                registry: ureg.name().into(),
                offset,
            };
            assert_fails(result, &expected);
        }
    }

    #[test]
    fn rejects_delta_from_another_registry() {
        let mut ureg = mks_registry();
        let other = mks_registry();
        let Some(Unit::Delta(m)) = other.get("m") else {
            panic!("m is not in the mks registry")
        };
        let result = ureg.add_point(PointDef::new("distance", "dist", &m, 0.0));
        let expected = UnitError::CrossRegistry {
            left: ureg.id(),
            right: other.id(),
        };
        assert_fails(result, &expected);
    }
}

mod add_scale {
    use super::*;

    #[test]
    fn returns_root_scale() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        let altitude = ureg
            .add_scale(ScaleDef::root("altitude", "alt", &m))
            .unwrap();
        assert_eq!(altitude.name(), "altitude");
        assert_eq!(altitude.symbol(), "alt");
        assert_eq!(altitude.unit(), &m);
        assert_eq!(altitude.dimension(), m.dimension());
        assert_eq!(altitude.registry_id(), ureg.id());
        assert!(altitude.is_root());
        assert_eq!(altitude.reference(), None);
        assert_eq!(altitude.zero(), None);
    }

    #[test]
    fn returns_scale_with_reference_and_zero() {
        let ureg = scales_registry();
        let above_airfield = ureg.scale("above_airfield").unwrap();
        assert_eq!(above_airfield.unit(), &parse_delta(&ureg, "ft"));
        assert!(!above_airfield.is_root());
        assert_eq!(above_airfield.reference(), ureg.scale("altitude"));
        assert_eq!(above_airfield.zero(), Some(250.0));
    }

    #[test]
    fn accepts_a_reference_that_has_a_reference() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let above_airfield = ureg.scale("above_airfield").unwrap();
        let above_tower = ureg
            .add_scale(ScaleDef::new(
                "above_tower",
                "atw",
                &m,
                &above_airfield,
                100.0,
            ))
            .unwrap();
        let reference = above_tower.reference().unwrap();
        assert_eq!(reference, above_airfield);
        assert_eq!(reference.reference(), ureg.scale("altitude"));
    }

    #[test]
    fn shares_identifiers_with_its_own_unit() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        let km = parse_delta(&ureg, "km");
        // The unit's symbol, the unit's name as an alias, and a prefixed form.
        ureg.add_scale(ScaleDef::root("height", "m", &m).alias("meter"))
            .unwrap();
        ureg.add_scale(ScaleDef::root("distance", "km", &km))
            .unwrap();
    }

    #[test]
    fn rejects_identifier_of_another_unit() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        let cases = [
            (ScaleDef::root("second", "alt", &m), "second"), // name
            (ScaleDef::root("altitude", "s", &m), "s"),      // symbol
            (ScaleDef::root("altitude", "alt", &m).alias("s"), "s"), // alias
            (ScaleDef::root("altitude", "km", &m), "km"),    // prefixed form
        ];
        for (def, taken) in cases {
            assert_fails(ureg.add_scale(def), &duplicate(taken));
        }
    }

    #[test]
    fn rejects_identifier_of_another_scale() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let cases = [
            (ScaleDef::root("altitude", "x", &m), "altitude"), // name
            (ScaleDef::root("x", "alt", &m), "alt"),           // symbol
            (ScaleDef::root("x", "y", &m).alias("aal"), "aal"), // alias
            (ScaleDef::root("alt", "x", &m), "alt"),           // name equal to a symbol
        ];
        for (def, taken) in cases {
            assert_fails(ureg.add_scale(def), &duplicate(taken));
        }
    }

    #[test]
    fn rejects_alias_repeating_an_identifier() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        let cases = [
            (
                ScaleDef::root("altitude", "alt", &m).alias("altitude"),
                "altitude",
            ),
            (ScaleDef::root("altitude", "alt", &m).alias("alt"), "alt"),
            (
                ScaleDef::root("altitude", "alt", &m)
                    .alias("elevation")
                    .alias("elevation"),
                "elevation",
            ),
        ];
        for (def, taken) in cases {
            assert_fails(ureg.add_scale(def), &duplicate(taken));
        }
    }

    #[test]
    fn rejects_invalid_identifier() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        let cases = [
            ScaleDef::root("1st", "alt", &m),
            ScaleDef::root("altitude", "1st", &m),
            ScaleDef::root("altitude", "alt", &m).alias("1st"),
        ];
        for def in cases {
            let expected = UnitError::InvalidName { name: "1st".into() };
            assert_fails(ureg.add_scale(def), &expected);
        }
    }

    #[test]
    fn rejects_non_finite_zero() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let altitude = ureg.scale("altitude").unwrap();
        for zero in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let result = ureg.add_scale(ScaleDef::new("invalid", "na", &m, &altitude, zero));
            let expected = UnitError::NonFiniteZero {
                name: "invalid".into(),
                registry: ureg.name().into(),
                zero,
            };
            assert_fails(result, &expected);
        }
    }

    #[test]
    fn rejects_zero_out_of_range_in_the_scale_unit() {
        let mut ureg = scales_registry();
        let mm = parse_delta(&ureg, "mm");
        let altitude = ureg.scale("altitude").unwrap();
        let result = ureg.add_scale(ScaleDef::new("invalid", "na", &mm, &altitude, f64::MAX));
        let expected = UnitError::ConversionOutOfRange {
            from: "m".into(),
            to: "mm".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_unit_from_another_registry() {
        let mut ureg = mks_registry();
        let other = mks_registry();
        let m = parse_delta(&other, "m");
        let result = ureg.add_scale(ScaleDef::root("altitude", "alt", &m));
        let expected = UnitError::CrossRegistry {
            left: ureg.id(),
            right: other.id(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_reference_from_another_registry() {
        let mut ureg = mks_registry();
        let other = scales_registry();
        let m = parse_delta(&ureg, "m");
        let altitude = other.scale("altitude").unwrap();
        let result = ureg.add_scale(ScaleDef::new("above_airfield", "aal", &m, &altitude, 250.0));
        let expected = UnitError::CrossRegistry {
            left: ureg.id(),
            right: other.id(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_unit_incompatible_with_the_reference() {
        let mut ureg = scales_registry();
        let s = parse_delta(&ureg, "s");
        let altitude = ureg.scale("altitude").unwrap();
        let result = ureg.add_scale(ScaleDef::new("elapsed", "el", &s, &altitude, 0.0));
        let expected = UnitError::IncompatibleDimensions {
            left: s.dimension().clone(),
            right: altitude.dimension().clone(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_unit_partially_compatible_with_the_reference() {
        let mut ureg = mks_registry();
        let rad = parse_delta(&ureg, "rad");
        let one = DeltaUnit::dimensionless();
        let bearing = ureg
            .add_scale(ScaleDef::root("bearing", "brg", &rad))
            .unwrap();
        let result = ureg.add_scale(ScaleDef::new("ratio", "rt", &one, &bearing, 0.0));
        let expected = UnitError::PartiallyCompatibleDimensions {
            left: one.dimension().clone(),
            right: rad.dimension().clone(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn unit_cannot_take_an_identifier_of_a_scale() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let cases = [
            (DerivedDef::new("altitude", "x", &m), "altitude"), // name
            (DerivedDef::new("x", "alt", &m), "alt"),           // symbol
            (DerivedDef::new("x", "y", &m).alias("aal"), "aal"), // alias
        ];
        for (def, taken) in cases {
            assert_fails(ureg.add_derived(def), &duplicate(taken));
        }
    }
}

mod scale {
    use super::*;

    #[test]
    fn finds_by_name_symbol_and_alias() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let depth = ureg
            .add_scale(ScaleDef::root("depth", "dep", &m).alias("sounding"))
            .unwrap();
        for ident in ["depth", "dep", "sounding"] {
            assert_eq!(ureg.scale(ident), Some(depth.clone()), "{ident}");
        }
        assert_eq!(ureg.scale("unknown"), None);
    }

    #[test]
    fn does_not_find_a_unit() {
        let ureg = scales_registry();
        for ident in ["m", "meter", "km"] {
            assert_eq!(ureg.scale(ident), None, "{ident}");
        }
    }

    #[test]
    fn unit_lookup_does_not_find_a_scale() {
        let ureg = scales_registry();
        for ident in ["altitude", "alt"] {
            assert_eq!(ureg.get(ident), None, "{ident}");
        }
    }

    #[test]
    fn shared_identifier_finds_the_unit_and_the_scale() {
        let mut ureg = mks_registry();
        let km = parse_delta(&ureg, "km");
        let distance = ureg
            .add_scale(ScaleDef::root("distance", "km", &km))
            .unwrap();
        assert_eq!(ureg.get("km"), Some(Unit::Delta(km)));
        assert_eq!(ureg.scale("km"), Some(distance));
    }

    #[test]
    fn unit_expression_rejects_a_scale() {
        let ureg = scales_registry();
        let cases = [
            ("altitude", "altitude"),   // name
            ("alt", "alt"),             // symbol
            ("altitude/s", "altitude"), // inside a compound
        ];
        for (expr, name) in cases {
            let expected = UnitError::ScaleInUnitExpression {
                name: name.into(),
                registry: ureg.name().into(),
            };
            assert_fails(ureg.parse(expr), &expected);
        }
    }

    #[test]
    fn unit_added_later_can_share_a_prefixed_form() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        let kft = ureg.add_scale(ScaleDef::root("kft", "kft_s", &m)).unwrap();
        let ft = ureg
            .add_derived(
                DerivedDef::new("foot", "ft", &m)
                    .factor(0.3048)
                    .prefixes(&["si"]),
            )
            .unwrap();
        // Not checked when the unit is added: `kft` now also reads as kilo + foot.
        let (factor, base) = parse_delta(&ureg, "kft").to_base().unwrap();
        assert_factor_close(factor, 304.8);
        assert_eq!(base, m);
        assert_ne!(parse_delta(&ureg, "kft"), ft);
        assert_eq!(ureg.scale("kft"), Some(kft));
    }

    #[test]
    fn scale_name_wins_over_a_refused_prefix() {
        let mut ureg = mks_registry();
        let m = parse_delta(&ureg, "m");
        // `kh` also reads as kilo + hour, and hours take no prefix.
        ureg.add_scale(ScaleDef::root("kh", "khs", &m)).unwrap();
        let expected = UnitError::ScaleInUnitExpression {
            name: "kh".into(),
            registry: ureg.name().into(),
        };
        assert_fails(ureg.parse("kh"), &expected);
    }
}

mod scale_conversion {
    use super::*;

    #[test]
    fn scales_of_a_registry_convert_as_defined() {
        let ureg = scales_registry();
        let above_airfield = ureg.scale("above_airfield").unwrap();
        let altitude = ureg.scale("altitude").unwrap();
        assert!(above_airfield.is_related_to(&altitude));
        let converter = above_airfield.converter_to(&altitude).unwrap();
        // 100 ft above the airfield is 30.48 m above it, so 280.48 m of altitude.
        assert_close(converter.apply(100.0), 280.48);
    }

    #[test]
    fn unrelated_scales_are_reported_by_symbol() {
        let ureg = scales_registry();
        let altitude = ureg.scale("altitude").unwrap();
        let road_position = ureg.scale("road_position").unwrap();
        assert!(!altitude.is_related_to(&road_position));
        let actual = altitude.converter_to(&road_position).unwrap_err();
        let expected = UnitError::UnrelatedScales {
            left: "alt".into(),
            right: "pos".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }

    #[test]
    fn unrelated_scales_are_reported_before_incompatible_dimensions() {
        let mut ureg = scales_registry();
        let s = parse_delta(&ureg, "s");
        let elapsed = ureg.add_scale(ScaleDef::root("elapsed", "el", &s)).unwrap();
        let altitude = ureg.scale("altitude").unwrap();
        let actual = altitude.converter_to(&elapsed).unwrap_err();
        let expected = UnitError::UnrelatedScales {
            left: "alt".into(),
            right: "el".into(),
        };
        assert!(errors_match(&actual, &expected), "{actual:?}");
    }
}

mod aliases {
    use super::*;

    /// `meter`/`m` (alias `metre`), `kilogram`/`kg` from stem `gram`/`g` (alias `gramme`),
    /// and `angstrom`/`Ang` (alias U+212B, the angstrom sign).
    fn alias_registry() -> UnitRegistry {
        let mut dims = DimRegistry::new("test-reg");
        let length = dims.add_base("length").unwrap();
        let mass = dims.add_base("mass").unwrap();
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
                .factor(1e-10)
                .alias("\u{212B}"),
        )
        .unwrap();
        ureg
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
    fn display_never_uses_alias() {
        let ureg = alias_registry();
        assert_eq!(ureg.parse("metre").unwrap().to_string(), "m");
        assert_eq!(ureg.parse("kilometre").unwrap().to_string(), "km");
    }

    /// A dimensionless unit `x`/`X` to hang aliases on.
    fn x_def() -> DerivedDef {
        DerivedDef::new("x", "X", &DeltaUnit::dimensionless())
    }

    #[test]
    fn rejects_invalid_alias() {
        let mut ureg = alias_registry();
        let result = ureg.add_derived(x_def().alias("bad name"));
        let expected = UnitError::InvalidName {
            name: "bad name".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_taken_alias() {
        let mut ureg = alias_registry();
        let meter = ureg.get("m");
        let cases = ["m", "meter", "metre"]; // a symbol, a name, an alias
        for alias in cases {
            assert_fails(ureg.add_derived(x_def().alias(alias)), &duplicate(alias));
        }
        assert_eq!(ureg.get("m"), meter);
    }

    #[test]
    fn rejects_prefix_name_alias() {
        let mut ureg = alias_registry();
        assert_fails(ureg.add_derived(x_def().alias("kilo")), &duplicate("kilo"));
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
            assert_fails(ureg.add_derived(def), &duplicate(alias));
        }
    }

    #[test]
    fn rejects_folded_duplicate_alias() {
        let mut ureg = alias_registry();
        // Against the registry: the angstrom alias U+212B folds to U+00C5.
        let result = ureg.add_derived(x_def().alias("\u{C5}"));
        let expected = duplicate("\u{C5}");
        assert_fails(result, &expected);
        // Within the definition: micro sign U+00B5 and Greek mu U+03BC fold together.
        let result = ureg.add_derived(x_def().alias("\u{B5}x").alias("\u{3BC}x"));
        let expected = duplicate("\u{3BC}x");
        assert_fails(result, &expected);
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
        let mass = dims.add_base("mass").unwrap();
        let mut ureg = UnitRegistry::new("test-ureg", dims);
        ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
        for alias in ["kilogram", "kg"] {
            let def = BaseDef::new("gram", "g", &mass)
                .prefixes(&["si"])
                .alias(alias)
                .prefixed("kilo");
            assert_fails(ureg.add_base(def), &duplicate(alias));
        }
        assert!(ureg.base_unit(&mass).is_none());
        assert!(ureg.get("gram").is_none());
    }
}

mod get {
    use super::*;

    #[test]
    fn display_keeps_symbol_as_written() {
        let mut dims = DimRegistry::new("test-reg");
        let resistance = dims.add_base("resistance").unwrap();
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

mod parse_scale {
    use super::*;

    fn not_a_scale(name: &str) -> UnitError {
        UnitError::NotAScale {
            name: name.into(),
            registry: "test-ureg".into(),
        }
    }

    fn unknown_scale(name: &str) -> UnitError {
        UnitError::UnknownScale {
            name: name.into(),
            registry: "test-ureg".into(),
        }
    }

    #[test]
    fn finds_by_name_symbol_and_alias() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let depth = ureg
            .add_scale(ScaleDef::root("depth", "dep", &m).alias("below_surface"))
            .unwrap();
        for ident in ["depth", "dep", "below_surface"] {
            assert_eq!(ureg.parse_scale(ident).unwrap(), depth, "{ident}");
        }
    }

    #[test]
    fn ignores_surrounding_whitespace() {
        let ureg = scales_registry();
        assert_eq!(
            ureg.parse_scale("  alt\t").unwrap(),
            ureg.scale("alt").unwrap()
        );
    }

    #[test]
    fn says_that_a_unit_is_not_a_scale() {
        let ureg = scales_registry();
        // A registered unit, a prefixed form, a compound expression, and the unit one.
        for text in ["m", "foot", "km", "m/s", "1"] {
            assert_fails(ureg.parse_scale(text), &not_a_scale(text));
        }
    }

    #[test]
    fn reports_the_text_without_its_surrounding_whitespace() {
        let ureg = scales_registry();
        assert_fails(ureg.parse_scale(" m "), &not_a_scale("m"));
        assert_fails(ureg.parse_scale(" parsec "), &unknown_scale("parsec"));
    }

    #[test]
    fn finds_the_scale_of_an_identifier_shared_with_its_unit() {
        let mut ureg = scales_registry();
        let ft = parse_delta(&ureg, "ft");
        let foot = ureg.add_scale(ScaleDef::root("foot", "ft", &ft)).unwrap();
        assert_eq!(ureg.parse_scale("ft").unwrap(), foot);
        assert_eq!(ureg.parse_scale("foot").unwrap(), foot);
    }

    #[test]
    fn rejects_unknown_text() {
        let ureg = scales_registry();
        // Neither a scale nor a unit, a scale in an expression, a factor, and no text.
        for text in ["parsec", "alt/s", "2 m", ""] {
            assert_fails(ureg.parse_scale(text), &unknown_scale(text));
        }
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
        let length = dims.add_base("length").unwrap();
        let mass = dims.add_base("mass").unwrap();
        let time = dims.add_base("time").unwrap();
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
    fn rejects_unknown_default() {
        let mut ureg = registry();
        let result = ureg.set_default_system("SI");
        let expected = UnitError::UnknownSystem {
            name: "SI".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn rejects_duplicate_name() {
        let mut ureg = registry();
        ureg.add_system(cgs(&ureg)).unwrap();
        assert_fails(ureg.add_system(System::new("CGS")), &duplicate("CGS"));
    }

    #[test]
    fn rejects_two_units_for_one_axis() {
        let mut ureg = registry();
        let system = System::new("odd")
            .unit(&parse_delta(&ureg, "cm"))
            .unit(&parse_delta(&ureg, "ft"));
        let result = ureg.add_system(system);
        let expected = UnitError::DuplicateSystemUnit {
            system: "odd".into(),
            unit: "ft".into(),
            existing: "cm".into(),
        };
        assert_fails(result, &expected);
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
        let (mut ureg, length) = length_registry();
        ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
        ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
            .unwrap();
        let system = System::new("CGS").unit(&parse_delta(&ureg, "cm"));
        ureg.add_system(system).unwrap();
        let result = ureg.remove("m");
        let expected = UnitError::RemovalBlocked {
            name: "meter".into(),
            dependents: vec!["system CGS".into()],
        };
        assert_fails(result, &expected);
    }
}

mod shared_dims {
    use super::*;

    #[test]
    fn shares_a_dimension_registry_given_as_an_arc() {
        let mut dims = DimRegistry::new("test-reg");
        dims.add_base("length").unwrap();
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
        for (expr, factor, base) in cases {
            assert_expands_to(&ureg, expr, factor, base);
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
        let length = dims.add_base("length").unwrap();
        let time = dims.add_base("time").unwrap();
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
        let length = dims.add_base("length").unwrap();
        let time = dims.add_base("time").unwrap();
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
        let length = dims.add_base("length").unwrap();
        let time = dims.add_base("time").unwrap();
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
                .factor(1e-10)
                .prefixes(&["si"]),
        )
        .unwrap();
        assert_expands_to(&ureg, "µm", 1e-6, "m");
        assert_expands_to(&ureg, "µÅ", 1e-16, "m");
    }

    #[test]
    fn accepts_symbol_only_names() {
        let mut ureg = mks_registry();
        ureg.add_derived(DerivedDef::new("percent", "%", &DeltaUnit::dimensionless()).factor(0.01))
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
            let result = ureg.parse(expr);
            let expected = UnitError::NotPrefixable {
                name: stem.into(),
                registry: ureg.name().into(),
            };
            assert_fails(result, &expected);
        }
    }

    #[test]
    fn rejects_unknown_prefix_or_stem() {
        let ureg = mks_registry();
        let cases = ["xm", "kfoo"];
        for expr in cases {
            let result = ureg.parse(expr);
            let expected = UnitError::UnknownUnit {
                name: expr.into(),
                registry: ureg.name().into(),
            };
            assert_fails(result, &expected);
        }
    }

    #[test]
    fn rejects_prefix_overflowing_stem_numerical_factor() {
        let mut ureg = mks_registry();
        ureg.add_prefix("quetta", "Q", 1e30, "si").unwrap();
        let Some(Unit::Delta(m)) = ureg.get("m") else {
            panic!("meter is not a delta unit");
        };
        ureg.add_derived(
            DerivedDef::new("giant", "gnt", &m)
                .factor(1e300)
                .prefixes(&["si"]),
        )
        .unwrap();
        let result = ureg.parse("Qgnt");
        let expected = UnitError::NumericalFactorOutOfRange {
            unit: "quettagiant".into(),
        };
        assert_fails(result, &expected);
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
        let result = ureg.add_derived(DerivedDef::from_expr("x", "X", "degC").prefixes(&["si"]));
        let expected = UnitError::NotComposable {
            name: "degree_Celsius".into(),
        };
        assert_fails(result, &expected);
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
        let Some(Entry::Delta(atom)) = ureg.units.find(name) else {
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
        let (mut ureg, length) = length_registry();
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
    fn blocked_by_dependents() {
        let mut ureg = mks_registry();
        let result = ureg.remove("m");
        let expected = UnitError::RemovalBlocked {
            name: "meter".into(),
            dependents: vec!["joule".into()],
        };
        assert_fails(result, &expected);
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
        let Some(Entry::Delta(joule)) = ureg.units.find("J") else {
            panic!("J is not a registered delta unit");
        };
        let joule_id = joule.id;
        ureg.remove("J").unwrap();
        assert!(!ureg.prefixed.has_stem(joule_id));
    }

    #[test]
    fn is_blocked_by_a_compound_base_over_its_axis() {
        let (mut ureg, force) = force_registry();
        ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
        let result = ureg.remove("m");
        let expected = UnitError::RemovalBlocked {
            name: "meter".into(),
            dependents: vec!["newton".into()],
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn frees_the_axis_of_a_compound_base() {
        let (mut ureg, force, ..) = force_registry();
        ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
        ureg.remove("N").unwrap();
        let pound_force = BaseDef::new("pound_force", "lbf", &force);
        assert!(ureg.add_base(pound_force).is_ok());
    }

    #[test]
    fn scale_measured_in_a_unit_is_a_dependent() {
        let ureg = scales_registry();
        assert_eq!(dependents_of(&ureg, "ft"), ["scale above_airfield"]);
    }

    #[test]
    fn scale_measured_in_a_unit_that_expands_to_it_is_a_dependent() {
        let ureg = scales_registry();
        assert_eq!(
            dependents_of(&ureg, "m"),
            [
                "foot",
                "joule",
                "scale above_airfield",
                "scale altitude",
                "scale road_position"
            ]
        );
    }

    #[test]
    fn scale_on_prefixed_unit_depends_on_the_base() {
        let mut ureg = mks_registry();
        let km = parse_delta(&ureg, "km");
        ureg.add_scale(ScaleDef::root("chainage", "ch", &km))
            .unwrap();
        assert!(dependents_of(&ureg, "m").contains(&"scale chainage".to_string()));
    }

    #[test]
    fn is_blocked_by_a_scale_measured_in_it() {
        let mut ureg = scales_registry();
        let result = ureg.remove("ft");
        let expected = UnitError::RemovalBlocked {
            name: "foot".into(),
            dependents: vec!["scale above_airfield".into()],
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn is_blocked_by_a_scale_sharing_its_identifiers() {
        let mut ureg = scales_registry();
        let ft = parse_delta(&ureg, "ft");
        ureg.add_scale(ScaleDef::root("foot", "ft", &ft)).unwrap();
        let result = ureg.remove("ft");
        let expected = UnitError::RemovalBlocked {
            name: "foot".into(),
            dependents: vec!["scale above_airfield".into(), "scale foot".into()],
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn removing_its_scales_first_unblocks() {
        let mut ureg = scales_registry();
        ureg.remove_scale("above_airfield").unwrap();
        assert!(ureg.remove("ft").is_ok_and(|unit| unit.is_some()));
        assert!(ureg.get("ft").is_none());
    }
}

mod remove_scale {
    use super::*;

    /// [`scales_registry`] with `above_tower` in `m`, its zero at 100 on `above_airfield`.
    fn tower_registry() -> UnitRegistry {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let above_airfield = ureg.scale("above_airfield").unwrap();
        ureg.add_scale(ScaleDef::new(
            "above_tower",
            "atw",
            &m,
            &above_airfield,
            100.0,
        ))
        .unwrap();
        ureg
    }

    #[test]
    fn unknown_identifier_is_none() {
        let mut ureg = scales_registry();
        assert!(
            ureg.remove_scale("depth")
                .is_ok_and(|scale| scale.is_none())
        );
    }

    #[test]
    fn unit_identifier_is_none_and_the_unit_stays() {
        let mut ureg = scales_registry();
        assert!(ureg.remove_scale("ft").is_ok_and(|scale| scale.is_none()));
        assert!(ureg.get("ft").is_some());
    }

    #[test]
    fn returns_the_removed_scale() {
        let mut ureg = scales_registry();
        let road_position = ureg.scale("road_position").unwrap();
        let removed = ureg.remove_scale("road_position").unwrap();
        assert_eq!(removed, Some(road_position));
    }

    #[test]
    fn removes_by_name_symbol_or_alias_and_frees_every_identifier() {
        let identifiers = ["depth", "dep", "below_surface"];
        for ident in identifiers {
            let mut ureg = scales_registry();
            let m = parse_delta(&ureg, "m");
            ureg.add_scale(ScaleDef::root("depth", "dep", &m).alias("below_surface"))
                .unwrap();
            assert!(
                ureg.remove_scale(ident).is_ok_and(|scale| scale.is_some()),
                "{ident}"
            );
            for freed in identifiers {
                assert!(ureg.scale(freed).is_none(), "{freed} after {ident}");
            }
        }
    }

    #[test]
    fn is_blocked_by_every_scale_placed_on_it() {
        let mut ureg = tower_registry();
        let result = ureg.remove_scale("alt");
        let expected = UnitError::RemovalBlocked {
            name: "altitude".into(),
            dependents: vec!["scale above_airfield".into(), "scale above_tower".into()],
        };
        assert_fails(result, &expected);
        assert!(ureg.scale("altitude").is_some());
    }

    #[test]
    fn is_blocked_only_by_the_scales_placed_on_it() {
        let mut ureg = tower_registry();
        let result = ureg.remove_scale("above_airfield");
        let expected = UnitError::RemovalBlocked {
            name: "above_airfield".into(),
            dependents: vec!["scale above_tower".into()],
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn removing_dependents_first_unblocks() {
        let mut ureg = tower_registry();
        for name in ["above_tower", "above_airfield", "altitude"] {
            assert!(
                ureg.remove_scale(name).is_ok_and(|scale| scale.is_some()),
                "{name}"
            );
        }
        assert!(ureg.scale("altitude").is_none());
        assert!(ureg.scale("road_position").is_some());
    }

    #[test]
    fn removed_scale_still_converts() {
        let mut ureg = scales_registry();
        let above_airfield = ureg.remove_scale("above_airfield").unwrap().unwrap();
        let altitude = ureg.scale("altitude").unwrap();
        let converter = above_airfield.converter_to(&altitude).unwrap();
        assert_close(converter.apply(100.0), 280.48);
    }

    #[test]
    fn leaves_the_unit_sharing_its_identifiers() {
        let mut ureg = scales_registry();
        let ft = parse_delta(&ureg, "ft");
        ureg.add_scale(ScaleDef::root("foot", "ft", &ft)).unwrap();
        ureg.remove_scale("ft").unwrap();
        assert!(ureg.scale("ft").is_none());
        assert_eq!(ureg.get("ft"), Some(Unit::Delta(ft)));
    }

    #[test]
    fn unit_can_take_a_freed_identifier() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        ureg.remove_scale("road_position").unwrap();
        let result = ureg.add_derived(DerivedDef::new("road_position", "pos", &m).factor(2.0));
        assert!(result.is_ok());
    }

    #[test]
    fn freed_identifier_is_an_unknown_unit() {
        let mut ureg = scales_registry();
        ureg.remove_scale("road_position").unwrap();
        let result = ureg.parse("pos");
        let expected = UnitError::UnknownUnit {
            name: "pos".into(),
            registry: "test-ureg".into(),
        };
        assert_fails(result, &expected);
    }

    #[test]
    fn readded_root_is_unrelated_to_the_old_one() {
        let mut ureg = scales_registry();
        let m = parse_delta(&ureg, "m");
        let old = ureg.remove_scale("road_position").unwrap().unwrap();
        let new = ureg
            .add_scale(ScaleDef::root("road_position", "pos", &m))
            .unwrap();
        assert_ne!(old, new);
        assert!(!old.is_related_to(&new));
    }

    #[test]
    fn readded_scale_on_the_same_root_converts_from_the_old_one() {
        let mut ureg = scales_registry();
        let ft = parse_delta(&ureg, "ft");
        let altitude = ureg.scale("altitude").unwrap();
        let old = ureg.remove_scale("above_airfield").unwrap().unwrap();
        let new = ureg
            .add_scale(ScaleDef::new(
                "above_airfield",
                "aal",
                &ft,
                &altitude,
                300.0,
            ))
            .unwrap();
        assert_ne!(old, new);
        // The old zero is at 250 m of altitude, 50 m below the new one.
        let converter = old.converter_to(&new).unwrap();
        assert_close(converter.apply(0.0), -50.0 / 0.3048);
    }
}

#[cfg(feature = "toml")]
mod from_toml_file {
    use super::*;
    use std::io::Write;

    /// A dimension registry with `length`.
    fn dims() -> DimRegistry {
        let mut dims = DimRegistry::new("test-reg");
        dims.add_base("length").unwrap();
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
    fn reports_a_missing_file_as_io() {
        let path = std::env::temp_dir().join("inchworm-nonexistent.toml");
        let Err(UnitError::Io {
            path: reported,
            source,
        }) = UnitRegistry::from_toml_file(&path, dims())
        else {
            panic!("expected an Io error");
        };
        assert_eq!(reported, path);
        assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn reports_a_file_that_is_not_utf8_as_invalid() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(b"schema = 1\n\xFF").unwrap();
        let result = UnitRegistry::from_toml_file(file.path(), dims());
        assert!(matches!(result, Err(UnitError::DefinitionFile(_))));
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
            let dimension = dims.add_base("dimension").unwrap();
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
