//! The prebuilt standard-units registry.
//!
//! Built by parsing the embedded `data/standard.toml`. Infallibility is guaranteed by a unit test.

use inchworm_dimensions::DimRegistry;

use crate::UnitRegistry;

pub(crate) const STANDARD_TOML: &str = include_str!("../data/standard.toml");

impl UnitRegistry {
    /// A fresh, independently mutable registry of standard units, on
    /// [`DimRegistry::standard`]: the SI base and named derived units with all 24 SI
    /// prefixes, the non-SI units accepted for use with the SI (minute, hour, day, degree,
    /// liter, tonne, electronvolt, ...), common US customary units (inch, foot, mile, pound,
    /// gallon, ...), CGS mechanical units, and the Celsius, Fahrenheit and Rankine scales.
    pub fn standard() -> Self {
        let dims = DimRegistry::standard();
        Self::from_toml_str(STANDARD_TOML, dims)
            .expect("standard registry must be loaded correctly")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Unit, UnitError, test_utils::assert_close};
    use inchworm_dimensions::{CompatPolicy, CompatRule};

    /// The factor converting 1 `from` to `to` in the standard registry.
    fn factor(ureg: &UnitRegistry, from: &str, to: &str) -> f64 {
        let from_unit = ureg.parse(from).unwrap_or_else(|e| panic!("{from}: {e}"));
        let to_unit = ureg.parse(to).unwrap_or_else(|e| panic!("{to}: {e}"));
        from_unit
            .converter_to(&to_unit)
            .unwrap_or_else(|e| panic!("{from} -> {to}: {e}"))
            .apply(1.0)
    }

    /// Whether converting `from` to `to` fails as partially compatible.
    fn partially_compatible(ureg: &UnitRegistry, from: &str, to: &str) -> bool {
        let from_unit = ureg.parse(from).unwrap();
        let to_unit = ureg.parse(to).unwrap();
        matches!(
            from_unit.converter_to(&to_unit),
            Err(UnitError::PartiallyCompatibleDimensions { .. })
        )
    }

    /// `unit` reduced in the standard system `system`: the factor and the reduced unit.
    fn reduce(ureg: &UnitRegistry, system: &str, unit: &str) -> (f64, Unit) {
        let Unit::Delta(unit) = ureg.parse(unit).unwrap() else {
            panic!("{unit} is not a delta unit")
        };
        let (factor, reduced) = ureg.system(system).unwrap().reduce(&unit).unwrap();
        (factor, Unit::Delta(reduced))
    }

    /// The symbol of `system`'s preferred unit for the dimension of `unit`, if any.
    fn preferred(ureg: &UnitRegistry, system: &str, unit: &str) -> Option<String> {
        let dimension = ureg.parse(unit).unwrap().dimension().clone();
        ureg.system(system)
            .unwrap()
            .preferred_for(&dimension)
            .map(ToString::to_string)
    }

    #[test]
    fn standard_registry_loads() {
        let ureg = UnitRegistry::standard();
        assert_eq!(ureg.name(), "standard");
        assert!(ureg.get("meter").is_some());
    }

    #[test]
    fn si_is_the_default_system() {
        let ureg = UnitRegistry::standard();
        assert_eq!(ureg.default_system().unwrap().name(), "SI");
    }

    #[test]
    fn converts_temperature_readings() {
        let ureg = UnitRegistry::standard();
        let kelvin = ureg.parse("K").unwrap();
        for (reading, zero_in_kelvin) in [("°C", 273.15), ("°F", 255.37222222222223)] {
            let converter = ureg.parse(reading).unwrap().converter_to(&kelvin).unwrap();
            assert_close(converter.apply(0.0), zero_in_kelvin);
        }
        let fahrenheit = ureg.parse("°F").unwrap();
        let celsius = ureg.parse("°C").unwrap();
        assert_close(
            fahrenheit.converter_to(&celsius).unwrap().apply(212.0),
            100.0,
        );
        assert!(matches!(celsius, Unit::Point(_)));
    }

    #[test]
    fn gray_is_joule_per_kilogram() {
        let ureg = UnitRegistry::standard();
        assert_close(factor(&ureg, "Gy", "J/kg"), 1.0);
        assert_close(factor(&ureg, "mGy", "Gy"), 1e-3);
    }

    #[test]
    fn sievert_is_not_interchangeable_with_gray() {
        let ureg = UnitRegistry::standard();
        for (from, to) in [("Sv", "Gy"), ("Sv", "J/kg"), ("Gy", "Sv")] {
            assert!(partially_compatible(&ureg, from, to), "{from} -> {to}");
        }
    }

    #[test]
    fn a_weighting_factor_turns_gray_into_sievert() {
        let ureg = UnitRegistry::standard();
        // Absorbed dose times a radiation weighting factor (in Sv/Gy) is an equivalent dose.
        assert_close(factor(&ureg, "Gy Sv/Gy", "Sv"), 1.0);
    }

    #[test]
    fn a_policy_permits_gray_to_sievert() {
        let ureg = UnitRegistry::standard();
        let dims = ureg.dims();
        let policy = CompatPolicy::strict().allow(CompatRule::Pair(
            dims.get("equivalent_dose").unwrap(),
            dims.get("absorbed_dose").unwrap(),
        ));
        let converter = ureg
            .parse("mGy")
            .unwrap()
            .converter_to_with(&ureg.parse("Sv").unwrap(), &policy)
            .unwrap();
        assert_close(converter.apply(1.0), 1e-3);
    }

    #[test]
    fn sievert_keeps_its_kind_in_base_units() {
        let ureg = UnitRegistry::standard();
        let Unit::Delta(sievert) = ureg.parse("mSv").unwrap() else {
            panic!("mSv is a delta unit")
        };
        let (factor, base) = sievert.to_base().unwrap();
        assert_close(factor, 1e-3);
        assert_eq!(base.to_string(), "Sv");
    }

    #[test]
    fn becquerel_is_not_interchangeable_with_hertz() {
        let ureg = UnitRegistry::standard();
        for (from, to) in [("Bq", "Hz"), ("Bq", "1/s"), ("Hz", "Bq")] {
            assert!(partially_compatible(&ureg, from, to), "{from} -> {to}");
        }
        assert_close(factor(&ureg, "kBq", "Bq"), 1e3);
    }

    #[test]
    fn disintegrations_per_minute_convert_to_becquerel() {
        let ureg = UnitRegistry::standard();
        assert_close(factor(&ureg, "dpm", "Bq"), 1.0 / 60.0);
    }

    #[test]
    fn effective_dose_is_an_alias_of_equivalent_dose() {
        let ureg = UnitRegistry::standard();
        let dims = ureg.dims();
        assert_eq!(dims.get("effective_dose"), dims.get("equivalent_dose"));
    }

    #[test]
    fn ambiguous_symbols_resolve_to_the_intended_unit() {
        let ureg = UnitRegistry::standard();
        // A prefix reading exists for each of these symbols, but the exact unit wins.
        let exact = [
            ("min", "minute"),
            ("ft", "foot"),
            ("Pa", "pascal"),
            ("cd", "candela"),
            ("nmi", "nautical_mile"),
            ("yd", "yard"),
            ("au", "astronomical_unit"),
            ("ha", "hectare"),
            ("mol", "mole"),
            ("mi", "mile"),
            ("kn", "knot"),
            ("ac", "acre"),
            ("tr", "turn"),
            ("hp", "horsepower"),
            ("gal", "gallon"),
            ("Gal", "galileo"),
            ("T", "tesla"),
            ("P", "poise"),
            ("h", "hour"),
            ("d", "day"),
            ("u", "unified_atomic_mass_unit"),
            ("°R", "degree_Rankine"),
        ];
        for (symbol, name) in exact {
            let unit = ureg.get(symbol);
            assert!(
                unit.is_some() && unit == ureg.get(name),
                "{symbol} is not {name}"
            );
        }
        // Without an exact unit, the prefix reading applies.
        for (prefixed, stem, expected) in [
            ("mm", "m", 1e-3),
            ("dm", "m", 0.1),
            ("ms", "s", 1e-3),
            ("mS", "S", 1e-3),
            ("mT", "T", 1e-3),
            ("PJ", "J", 1e15),
        ] {
            assert_close(factor(&ureg, prefixed, stem), expected);
        }
        // Non-prefixable stems refuse prefixes.
        for refused in ["kd", "kmin", "kin", "kft", "ku", "k°C"] {
            assert!(ureg.parse(refused).is_err(), "{refused} should not resolve");
        }
    }

    #[test]
    fn look_alikes_find_the_same_unit() {
        let ureg = UnitRegistry::standard();
        let cases = [
            ("\u{B5}m", "\u{3BC}m"), // micro sign, Greek mu
            ("\u{2126}", "\u{3A9}"), // ohm sign, Greek capital omega
            ("\u{212B}", "\u{C5}"),  // angstrom sign, Latin capital A with ring
            ("\u{212A}", "K"),       // kelvin sign, Latin capital K
            ("\u{2103}", "°C"),      // degree Celsius sign
            ("\u{2109}", "°F"),      // degree Fahrenheit sign
        ];
        for (look_alike, canonical) in cases {
            assert_eq!(ureg.get(look_alike), ureg.get(canonical), "{look_alike}");
            assert!(ureg.get(canonical).is_some(), "{canonical}");
        }
    }

    #[test]
    fn ratios_are_bare_dimensionless_numbers() {
        let ureg = UnitRegistry::standard();
        for (ratio, expected) in [("%", 1e-2), ("‰", 1e-3), ("ppm", 1e-6)] {
            assert_close(factor(&ureg, ratio, "1"), expected);
        }
        assert_close(factor(&ureg, "%", "ppm"), 1e4);
        // Bare numbers, not a kind: a ratio and an angle or a strain do not mix without a policy.
        assert!(partially_compatible(&ureg, "%", "rad"));
    }

    #[test]
    fn information_units_take_si_and_binary_multiples() {
        let ureg = UnitRegistry::standard();
        for (from, to, expected) in [
            ("B", "bit", 8.0),
            ("kB", "B", 1e3),
            ("KiB", "B", 1024.0),
            ("MiB", "KiB", 1024.0),
            ("Gibit", "bit", 1073741824.0),
            ("QiB", "B", 2f64.powi(100)),
        ] {
            assert_close(factor(&ureg, from, to), expected);
        }
    }

    #[test]
    fn information_units_refuse_submultiples() {
        let ureg = UnitRegistry::standard();
        // `dB` stays free for the decibel: it is not a decibyte.
        for (refused, prefix) in [("mB", "milli"), ("dB", "deci"), ("μbit", "micro")] {
            let actual = ureg.parse(refused).unwrap_err();
            assert!(
                matches!(&actual, UnitError::PrefixNotAccepted { prefix: p, .. } if p == prefix),
                "{refused}: {actual:?}"
            );
        }
    }

    #[test]
    fn other_units_refuse_binary_prefixes() {
        let ureg = UnitRegistry::standard();
        for refused in ["Kim", "Mis", "GiJ"] {
            let actual = ureg.parse(refused).unwrap_err();
            assert!(
                matches!(&actual, UnitError::PrefixNotAccepted { family, .. } if family == "binary"),
                "{refused}: {actual:?}"
            );
        }
    }

    #[test]
    fn systems_reduce_to_their_own_units() {
        let ureg = UnitRegistry::standard();
        let cases = [
            ("SI", "km/h", 1.0 / 3.6, "m/s"),
            ("CGS", "N", 1e5, "g cm / s^2"),
            ("CGS", "A", 1.0, "A"),
            (
                "imperial",
                "J",
                1.0 / (0.45359237 * 0.3048 * 0.3048),
                "lb ft^2 / s^2",
            ),
            ("imperial", "K", 1.8, "°R"),
        ];
        for (system, unit, factor, reduced) in cases {
            let (actual_factor, actual) = reduce(&ureg, system, unit);
            assert_close(actual_factor, factor);
            assert_eq!(actual, ureg.parse(reduced).unwrap(), "{unit} in {system}");
        }
    }

    #[test]
    fn systems_prefer_their_named_units() {
        let ureg = UnitRegistry::standard();
        let cases = [
            ("SI", "kg m^2 / s^2", Some("J")),
            ("SI", "1/s", Some("Hz")),
            ("SI", "N m / rad", None),
            ("SI", "m^2 / s^2", None),
            ("CGS", "g cm / s^2", Some("dyn")),
            ("imperial", "lb ft / s^2", Some("lbf")),
        ];
        for (system, unit, expected) in cases {
            assert_eq!(
                preferred(&ureg, system, unit).as_deref(),
                expected,
                "{unit} in {system}"
            );
        }
    }
}
