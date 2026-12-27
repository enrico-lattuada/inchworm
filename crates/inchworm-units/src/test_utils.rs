use inchworm_dimensions::{DimRegistry, Dimension, DimensionError, Exp};

use crate::{
    BaseDef, DeltaUnit, DerivedDef, PointDef, Scale, ScaleDef, Unit, UnitError, UnitId,
    UnitRegistry, UnitRegistryId,
    atom::{AtomData, AtomKind, Expansion, PointAtom, PointData, UnitAtom},
    factor::Factor,
    scale::{ScaleAtom, ScaleData},
};

use proptest::prelude::*;

/// Build a `UnitAtom` with `name = symbol` and no prefix families
pub(crate) fn make_atom(
    registry_id: UnitRegistryId,
    symbol: &str,
    dimension: Dimension,
) -> UnitAtom {
    let data = AtomData {
        id: UnitId::next(),
        registry_id,
        name: symbol.into(),
        symbol: symbol.into(),
        dimension,
        prefix_families: Box::default(),
        kind: AtomKind::Base,
        aliases: Box::default(),
    };
    UnitAtom::new(data)
}

/// Build a `Derived` `UnitAtom` with `name = symbol` and no prefix families
pub(crate) fn make_derived_atom(
    registry_id: UnitRegistryId,
    symbol: &str,
    definition: &DeltaUnit,
    factor: Factor,
) -> UnitAtom {
    let data = AtomData {
        id: UnitId::next(),
        registry_id,
        name: symbol.into(),
        symbol: symbol.into(),
        dimension: definition.dimension().clone(),
        prefix_families: Box::default(),
        kind: AtomKind::Derived(Box::new(
            Expansion::new(symbol, definition, factor).unwrap(),
        )),
        aliases: Box::default(),
    };
    UnitAtom::new(data)
}

/// Build a `PointAtom` with `name = symbol`
pub(crate) fn make_point_atom(
    registry_id: UnitRegistryId,
    symbol: &str,
    delta: &DeltaUnit,
    offset: f64,
) -> PointAtom {
    let data = PointData {
        id: UnitId::next(),
        registry_id,
        name: symbol.into(),
        symbol: symbol.into(),
        delta: delta.clone(),
        offset,
        aliases: Box::default(),
    };
    PointAtom::new(data)
}

/// Build a `ScaleAtom` with `name = symbol`: a root, or with its zero at the given value on
/// the given reference.
pub(crate) fn make_scale_atom(
    registry_id: UnitRegistryId,
    symbol: &str,
    unit: &DeltaUnit,
    anchor: Option<(&ScaleAtom, f64)>,
) -> ScaleAtom {
    let def = match anchor {
        None => ScaleDef::root(symbol, symbol, unit),
        Some((reference, zero)) => {
            ScaleDef::new(symbol, symbol, unit, &Scale::from_atom(reference), zero)
        }
    };
    ScaleAtom::new(ScaleData::new(registry_id, &def).unwrap())
}

/// A [`UnitError::Parse`] at `offset`, to compare against with [`errors_match`]
/// (which ignores `src` and `message` for `Parse`).
pub(crate) fn parse_error_at(offset: usize) -> UnitError {
    UnitError::Parse {
        src: String::new(),
        offset,
        message: String::new(),
    }
}

fn floats_match(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

fn is_close(a: f64, b: f64, rtol: f64) -> bool {
    floats_match(a, b) || (a - b).abs() <= rtol * b.abs()
}

#[track_caller]
pub(crate) fn assert_factor_close(actual: f64, expected: f64) {
    let is_close = is_close(actual, expected, 1e-12);
    assert!(is_close, "{actual} is not close to {expected}")
}

#[track_caller]
pub(crate) fn assert_close(actual: f64, expected: f64) {
    let (atol, rtol) = (1e-12, 1e-12);
    let is_close =
        floats_match(actual, expected) || (actual - expected).abs() <= atol + rtol * expected.abs();
    assert!(is_close, "{actual} is not close to {expected}")
}

#[track_caller]
pub(crate) fn parse_delta(ureg: &UnitRegistry, expr: &str) -> DeltaUnit {
    match ureg.parse(expr) {
        Ok(Unit::Delta(delta)) => delta,
        other => panic!("`{expr}` should parse to a delta unit, got {other:?}"),
    }
}

#[track_caller]
pub(crate) fn assert_expands_to(ureg: &UnitRegistry, expr: &str, factor: f64, base: &str) {
    let (actual_factor, actual_base) = parse_delta(ureg, expr).to_base().unwrap();
    assert!(
        is_close(actual_factor, factor, 1e-12),
        "`{expr}` expands with factor {actual_factor}, expected {factor}"
    );
    assert_eq!(
        actual_base,
        parse_delta(ureg, base),
        "`{expr}` should expand to `{base}`"
    );
}

fn dimension_errors_match(actual: &DimensionError, expected: &DimensionError) -> bool {
    if std::mem::discriminant(actual) == std::mem::discriminant(expected) {
        match (actual, expected) {
            (DimensionError::ZeroDenominator, DimensionError::ZeroDenominator) => true,
            (DimensionError::ExponentOverflow, DimensionError::ExponentOverflow) => true,
            (
                DimensionError::DuplicateName { name, registry },
                DimensionError::DuplicateName {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                DimensionError::InvalidName { name },
                DimensionError::InvalidName {
                    name: expected_name,
                },
            ) => name == expected_name,
            (
                DimensionError::CrossRegistry { left, right },
                DimensionError::CrossRegistry {
                    left: expected_left,
                    right: expected_right,
                },
            ) => left == expected_left && right == expected_right,
            (
                DimensionError::RemovalBlocked { name, dependents },
                DimensionError::RemovalBlocked {
                    name: expected_name,
                    dependents: expected_dependents,
                },
            ) => {
                let mut dependents = dependents.clone();
                let mut expected_dependents = expected_dependents.clone();
                dependents.sort();
                expected_dependents.sort();
                name == expected_name && dependents == expected_dependents
            }
            (
                DimensionError::UnknownDimension { name, registry },
                DimensionError::UnknownDimension {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                DimensionError::Parse { offset, .. },
                DimensionError::Parse {
                    offset: expected_offset,
                    ..
                },
            ) => offset == expected_offset,
            (
                DimensionError::CyclicDefinition { names },
                DimensionError::CyclicDefinition {
                    names: expected_names,
                },
            ) => {
                let mut names = names.clone();
                let mut expected_names = expected_names.clone();
                names.sort();
                expected_names.sort();
                names == expected_names
            }
            (
                DimensionError::NotDimensionless { name, signature },
                DimensionError::NotDimensionless {
                    name: expected_name,
                    signature: expected_signature,
                },
            ) => name == expected_name && signature == expected_signature,
            #[cfg(feature = "toml")]
            (DimensionError::DefinitionFile(src), DimensionError::DefinitionFile(expected_src)) => {
                src == expected_src
            }
            (DimensionError::EmptyPiInput, DimensionError::EmptyPiInput) => true,
            _ => false,
        }
    } else {
        false
    }
}

pub(crate) fn errors_match(actual: &UnitError, expected: &UnitError) -> bool {
    if std::mem::discriminant(actual) == std::mem::discriminant(expected) {
        match (actual, expected) {
            (
                UnitError::DuplicateName { name, registry },
                UnitError::DuplicateName {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::InvalidName { name },
                UnitError::InvalidName {
                    name: expected_name,
                },
            ) => name == expected_name,
            (
                UnitError::UnknownUnit { name, registry },
                UnitError::UnknownUnit {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::UnknownPrefix { name, registry },
                UnitError::UnknownPrefix {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::NotPrefixable { name, registry },
                UnitError::NotPrefixable {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::PrefixNotAccepted {
                    prefix,
                    family,
                    unit,
                    registry,
                },
                UnitError::PrefixNotAccepted {
                    prefix: expected_prefix,
                    family: expected_family,
                    unit: expected_unit,
                    registry: expected_registry,
                },
            ) => {
                prefix == expected_prefix
                    && family == expected_family
                    && unit == expected_unit
                    && registry == expected_registry
            }
            (
                UnitError::UnknownPrefixFamily { family, registry },
                UnitError::UnknownPrefixFamily {
                    family: expected_family,
                    registry: expected_registry,
                },
            ) => family == expected_family && registry == expected_registry,
            (
                UnitError::CrossRegistry { left, right },
                UnitError::CrossRegistry {
                    left: expected_left,
                    right: expected_right,
                },
            ) => left == expected_left && right == expected_right,
            (
                UnitError::InvalidFactor {
                    name,
                    registry,
                    factor,
                },
                UnitError::InvalidFactor {
                    name: expected_name,
                    registry: expected_registry,
                    factor: expected_factor,
                },
            ) => {
                name == expected_name
                    && registry == expected_registry
                    && is_close(*factor, *expected_factor, 0.0)
            }
            (
                UnitError::NumericalFactorOutOfRange { unit },
                UnitError::NumericalFactorOutOfRange {
                    unit: expected_unit,
                },
            ) => unit == expected_unit,
            (
                UnitError::NonFiniteZero {
                    name,
                    registry,
                    zero,
                },
                UnitError::NonFiniteZero {
                    name: expected_name,
                    registry: expected_registry,
                    zero: expected_zero,
                },
            ) => {
                name == expected_name
                    && registry == expected_registry
                    && is_close(*zero, *expected_zero, 0.0)
            }
            (
                UnitError::ScaleInUnitExpression { name, registry },
                UnitError::ScaleInUnitExpression {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::UnrelatedScales { left, right },
                UnitError::UnrelatedScales {
                    left: expected_left,
                    right: expected_right,
                },
            ) => left == expected_left && right == expected_right,
            (
                UnitError::UnknownScale { name, registry },
                UnitError::UnknownScale {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::NotAScale { name, registry },
                UnitError::NotAScale {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::NotComposable { name },
                UnitError::NotComposable {
                    name: expected_name,
                },
            ) => name == expected_name,
            (
                UnitError::InvalidBaseDimension { name, registry },
                UnitError::InvalidBaseDimension {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::DuplicateBase {
                    name,
                    existing,
                    registry,
                },
                UnitError::DuplicateBase {
                    name: expected_name,
                    existing: expected_existing,
                    registry: expected_registry,
                },
            ) => {
                name == expected_name
                    && existing == expected_existing
                    && registry == expected_registry
            }
            (
                UnitError::InvalidSystemUnit { system, unit },
                UnitError::InvalidSystemUnit {
                    system: expected_system,
                    unit: expected_unit,
                },
            ) => system == expected_system && unit == expected_unit,
            (
                UnitError::DuplicateSystemUnit {
                    system,
                    unit,
                    existing,
                },
                UnitError::DuplicateSystemUnit {
                    system: expected_system,
                    unit: expected_unit,
                    existing: expected_existing,
                },
            ) => {
                system == expected_system && unit == expected_unit && existing == expected_existing
            }
            (
                UnitError::UnknownSystem { name, registry },
                UnitError::UnknownSystem {
                    name: expected_name,
                    registry: expected_registry,
                },
            ) => name == expected_name && registry == expected_registry,
            (
                UnitError::NonFiniteOffset {
                    name,
                    registry,
                    offset,
                },
                UnitError::NonFiniteOffset {
                    name: expected_name,
                    registry: expected_registry,
                    offset: expected_offset,
                },
            ) => {
                name == expected_name
                    && registry == expected_registry
                    && is_close(*offset, *expected_offset, 0.0)
            }
            (
                UnitError::Parse { offset, .. },
                UnitError::Parse {
                    offset: expected_offset,
                    ..
                },
            ) => offset == expected_offset,
            (
                UnitError::IncompatibleDimensions { left, right },
                UnitError::IncompatibleDimensions {
                    left: expected_left,
                    right: expected_right,
                },
            ) => left == expected_left && right == expected_right,
            (
                UnitError::PartiallyCompatibleDimensions { left, right },
                UnitError::PartiallyCompatibleDimensions {
                    left: expected_left,
                    right: expected_right,
                },
            ) => left == expected_left && right == expected_right,
            (
                UnitError::ConversionOutOfRange { from, to },
                UnitError::ConversionOutOfRange {
                    from: expected_from,
                    to: expected_to,
                },
            ) => from == expected_from && to == expected_to,
            (
                UnitError::RemovalBlocked { name, dependents },
                UnitError::RemovalBlocked {
                    name: expected_name,
                    dependents: expected_dependents,
                },
            ) => name == expected_name && dependents == expected_dependents,
            (
                UnitError::CyclicDefinition { names },
                UnitError::CyclicDefinition {
                    names: expected_names,
                },
            ) => names == expected_names,
            #[cfg(feature = "toml")]
            (UnitError::DefinitionFile(src), UnitError::DefinitionFile(expected_src)) => {
                src == expected_src
            }
            (UnitError::Dimension(a), UnitError::Dimension(b)) => dimension_errors_match(a, b),
            _ => false,
        }
    } else {
        false
    }
}

/// A registry with:
/// - dimensions `length`, `mass`, `time`, `temperature`, `plane_angle`;
/// - prefixes `kilo`/`k`, `milli`/`m`, `centi`/`c`;
/// - base units `kilogram`/`kg` (prefixed, with stem `gram`/`g`), `meter`/`m`,
///   `second`/`s`, `kelvin`/`K`, `radian`/`rad`;
/// - derived units `joule`/`J` (`kg·m²/s²`), `delta_deg_Fahrenheit`/`delta_degF` (5/9 K),
///   `degree`/`deg` (π/180 rad), `hour`/`h` (3600 s);
/// - point units `degree_Celsius`/`degC` (`K` + 273.15) and
///   `degree_Fahrenheit`/`degF` (`delta_degF` + 459.67).
///
/// Built only through the public `add_*` methods, so it also exercises them.
pub(crate) fn mks_registry() -> UnitRegistry {
    let mut dims = DimRegistry::new("test-reg");
    let length = dims.add_base("length").unwrap();
    let mass = dims.add_base("mass").unwrap();
    let time = dims.add_base("time").unwrap();
    let temperature = dims.add_base("temperature").unwrap();
    let plane_angle = dims
        .add_dimensionless_expr("plane_angle", "length / length")
        .unwrap();
    let mut ureg = UnitRegistry::new("test-ureg", dims);
    ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
    ureg.add_prefix("milli", "m", 1e-3, "si").unwrap();
    ureg.add_prefix("centi", "c", 1e-2, "si").unwrap();
    let kg = ureg
        .add_base(
            BaseDef::new("gram", "g", &mass)
                .prefixes(&["si"])
                .prefixed("kilo"),
        )
        .unwrap();
    let m = ureg
        .add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
        .unwrap();
    let s = ureg
        .add_base(BaseDef::new("second", "s", &time).prefixes(&["si"]))
        .unwrap();
    let kelvin = ureg
        .add_base(BaseDef::new("kelvin", "K", &temperature).prefixes(&["si"]))
        .unwrap();
    let rad = ureg
        .add_base(BaseDef::new("radian", "rad", &plane_angle).prefixes(&["si"]))
        .unwrap();
    let pi = std::f64::consts::PI;
    ureg.add_derived(DerivedDef::new("degree", "deg", &rad).factor(pi / 180.0))
        .unwrap();
    ureg.add_derived(DerivedDef::new("hour", "h", &s).factor(3600.0))
        .unwrap();
    let m2 = m.try_pow(Exp::int(2)).unwrap();
    let s2 = s.try_pow(Exp::int(2)).unwrap();
    let joule_def = kg.try_mul(&m2).unwrap().try_div(&s2).unwrap();
    ureg.add_derived(DerivedDef::new("joule", "J", &joule_def).prefixes(&["si"]))
        .unwrap();
    let delta_deg_fahrenheit = ureg
        .add_derived(
            DerivedDef::new("delta_deg_Fahrenheit", "delta_degF", &kelvin).factor(5.0 / 9.0),
        )
        .unwrap();
    ureg.add_point(PointDef::new("degree_Celsius", "degC", &kelvin, 273.15))
        .unwrap();
    ureg.add_point(PointDef::new(
        "degree_Fahrenheit",
        "degF",
        &delta_deg_fahrenheit,
        459.67,
    ))
    .unwrap();
    ureg
}

/// Symbols from `mks_registry` to build random units from: base, derived,
/// and prefixed (`km`, interned on first use) units.
const SYMBOLS: &[&str] = &["m", "s", "kg", "K", "rad", "J", "deg", "h", "km"];

/// Small integer exponents, zero included, plus two fractional ones.
pub(crate) fn exponent() -> impl Strategy<Value = Exp> {
    prop_oneof![
        (-3i64..=3).prop_map(Exp::int),
        Just(Exp::new(1, 2).unwrap()),
        Just(Exp::new(-3, 2).unwrap()),
    ]
}

/// Up to four `(symbol, exponent)` factors; symbols may repeat.
pub(crate) fn factors() -> impl Strategy<Value = Vec<(&'static str, Exp)>> {
    prop::collection::vec((prop::sample::select(SYMBOLS), exponent()), 0..=4)
}

/// The product of `factors`, built in `ureg`.
pub(crate) fn build(ureg: &UnitRegistry, factors: &[(&str, Exp)]) -> DeltaUnit {
    factors
        .iter()
        .fold(DeltaUnit::dimensionless(), |unit, &(symbol, exp)| {
            let factor = parse_delta(ureg, symbol).try_pow(exp).unwrap();
            unit.try_mul(&factor).unwrap()
        })
}

/// Where the panic of `operation` is reported, as a file and a line; panics if it does not
/// panic.
pub(crate) fn panic_location(operation: impl FnOnce()) -> (String, u32) {
    use std::cell::RefCell;
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::Once;

    thread_local! {
        static LOCATION: RefCell<Option<(String, u32)>> = const { RefCell::new(None) };
    }
    // The hook is the only place that sees a panic's location. It is shared by every test of
    // the process, so it records per thread and then runs the hook it replaced.
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let location = info.location().map(|at| (at.file().to_owned(), at.line()));
            LOCATION.with(|slot| *slot.borrow_mut() = location);
            previous(info);
        }));
    });
    let outcome = panic::catch_unwind(AssertUnwindSafe(operation));
    assert!(outcome.is_err(), "the operation did not panic");
    LOCATION
        .with(|slot| slot.borrow_mut().take())
        .expect("the panic has a location")
}

/// Asserts that `$operation` panics and that the panic is reported at the line of this call,
/// which must hold the whole operation.
macro_rules! assert_panics_at_this_line {
    ($operation:expr) => {
        assert_eq!(
            $crate::test_utils::panic_location(|| {
                let _ = $operation;
            }),
            (file!().to_owned(), line!())
        )
    };
}
pub(crate) use assert_panics_at_this_line;
