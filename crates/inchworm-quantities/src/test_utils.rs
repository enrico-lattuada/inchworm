//! Shared test fixtures.

use std::sync::{Mutex, MutexGuard, PoisonError};

use inchworm_dimensions::DimRegistry;
use inchworm_units::{BaseDef, DerivedDef, PointDef, Scale, ScaleDef, Unit, UnitRegistry};

use crate::Quantity;

/// A registry built by hand, so it needs no `toml` feature, with:
/// - prefix `kilo`/`k`;
/// - base units `meter`/`m` (prefixable), `second`/`s`, `radian`/`rad`, and `kelvin`/`K`;
/// - derived unit `delta_degF` (5/9 K);
/// - point units `degree_Celsius`/`degC` (`K` + 273.15) and
///   `degree_Fahrenheit`/`degF` (`delta_degF` + 459.67).
pub(crate) fn test_registry() -> UnitRegistry {
    let mut dims = DimRegistry::new("test-reg");
    let length = dims.add_base("length").unwrap();
    let time = dims.add_base("time").unwrap();
    let temperature = dims.add_base("temperature").unwrap();
    let plane_angle = dims
        .add_dimensionless_expr("plane_angle", "length / length")
        .unwrap();
    let mut ureg = UnitRegistry::new("test-ureg", dims);
    ureg.add_prefix("kilo", "k", 1e3, "si").unwrap();
    ureg.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"]))
        .unwrap();
    ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
    ureg.add_base(BaseDef::new("radian", "rad", &plane_angle))
        .unwrap();
    let kelvin = ureg
        .add_base(BaseDef::new("kelvin", "K", &temperature))
        .unwrap();
    let delta_degf = ureg
        .add_derived(DerivedDef::new("delta_degF", "delta_degF", &kelvin).factor(5.0 / 9.0))
        .unwrap();
    ureg.add_point(PointDef::new("degree_Celsius", "degC", &kelvin, 273.15))
        .unwrap();
    ureg.add_point(PointDef::new(
        "degree_Fahrenheit",
        "degF",
        &delta_degf,
        459.67,
    ))
    .unwrap();
    ureg
}

/// [`test_registry`] with `foot`/`ft` and four scales: `altitude`/`alt` in `m`,
/// `above_airfield`/`aal` in `ft` with its zero at 250 on `altitude`, `above_tower`/`twr` in `m`
/// with its zero at 100 on `above_airfield`, and `road_position`/`pos` in `m`, related to none
/// of them.
pub(crate) fn scales_registry() -> UnitRegistry {
    let mut ureg = test_registry();
    let Unit::Delta(meter) = ureg.get("m").unwrap() else {
        panic!("meter should be a delta unit")
    };
    let foot = ureg
        .add_derived(DerivedDef::new("foot", "ft", &meter).factor(0.3048))
        .unwrap();
    let altitude = ureg
        .add_scale(ScaleDef::root("altitude", "alt", &meter))
        .unwrap();
    let above_airfield = ureg
        .add_scale(ScaleDef::new(
            "above_airfield",
            "aal",
            &foot,
            &altitude,
            250.0,
        ))
        .unwrap();
    ureg.add_scale(ScaleDef::new(
        "above_tower",
        "twr",
        &meter,
        &above_airfield,
        100.0,
    ))
    .unwrap();
    ureg.add_scale(ScaleDef::root("road_position", "pos", &meter))
        .unwrap();
    ureg
}

/// `expr` parsed in `ureg`; panics naming `expr` if it does not parse.
pub(crate) fn unit(ureg: &UnitRegistry, expr: &str) -> Unit {
    ureg.parse(expr).unwrap_or_else(|e| panic!("{expr}: {e}"))
}

/// The scale `name` of `ureg`; panics naming `name` if there is none.
pub(crate) fn scale(ureg: &UnitRegistry, name: &str) -> Scale {
    ureg.parse_scale(name)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Asserts that `actual` is within 1e-12 of `expected`, absolutely and relatively.
#[track_caller]
pub(crate) fn assert_close(actual: f64, expected: f64) {
    let close = (actual - expected).abs() <= 1e-12 + 1e-12 * expected.abs();
    assert!(close, "{actual} is not close to {expected}");
}

/// Asserts that `actual` and `expected` are the same physical quantity: `actual`, converted to
/// `expected`'s unit, has a magnitude within 1e-12 of `expected`, absolutely and relatively.
///
/// Only the values are compared, not the units: `1 km` and `1000 m` pass. Tests that pin the
/// unit of a result keep a separate `assert_eq!` on [`Quantity::unit`].
#[track_caller]
pub(crate) fn assert_quantity_close(actual: &Quantity<f64>, expected: &Quantity<f64>) {
    let converted = actual.to(expected.unit()).unwrap_or_else(|e| {
        panic!(
            "cannot compare {} {} with {} {}: {e}",
            actual.magnitude(),
            actual.unit(),
            expected.magnitude(),
            expected.unit()
        )
    });
    let (got, want) = (*converted.magnitude(), *expected.magnitude());
    assert!(
        (got - want).abs() <= 1e-12 + 1e-12 * want.abs(),
        "{} {} is {got} {}, not {want} {}",
        actual.magnitude(),
        actual.unit(),
        expected.unit(),
        expected.unit()
    );
}

/// Serialises the tests that read or change the global compatibility policy, since tests
/// run in parallel and share it. Hold the guard for the whole test: `let _lock = lock_global();`.
pub(crate) fn lock_global() -> MutexGuard<'static, ()> {
    static GLOBAL_LOCK: Mutex<()> = Mutex::new(());
    GLOBAL_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_same_quantity_in_another_unit() {
        let ureg = test_registry();
        assert_quantity_close(
            &Quantity::new(1.0, unit(&ureg, "km")),
            &Quantity::new(1000.0, unit(&ureg, "m")),
        );
    }

    #[test]
    #[should_panic(expected = "not 1000")]
    fn rejects_a_different_magnitude() {
        let ureg = test_registry();
        assert_quantity_close(
            &Quantity::new(1.001, unit(&ureg, "km")),
            &Quantity::new(1000.0, unit(&ureg, "m")),
        );
    }

    #[test]
    #[should_panic(expected = "cannot compare")]
    fn rejects_incompatible_units() {
        let ureg = test_registry();
        assert_quantity_close(
            &Quantity::new(1.0, unit(&ureg, "m")),
            &Quantity::new(1.0, unit(&ureg, "s")),
        );
    }
}
