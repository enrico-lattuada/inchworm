use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use inchworm_dimensions::{DimRegistry, Exp};
use inchworm_units::{BaseDef, DerivedDef, PointDef, Unit, UnitRegistry};

/// Same contents as the crate's `mks_registry` test fixture, built from the public API.
fn mks() -> UnitRegistry {
    let mut dims = DimRegistry::new("test-reg");
    let length = dims.add_base("length", None).unwrap();
    let mass = dims.add_base("mass", None).unwrap();
    let time = dims.add_base("time", None).unwrap();
    let temperature = dims.add_base("temperature", None).unwrap();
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
    ureg.add_derived(DerivedDef::new("degree", "deg", &rad).scale(pi / 180.0))
        .unwrap();
    ureg.add_derived(DerivedDef::new("hour", "h", &s).scale(3600.0))
        .unwrap();
    let m2 = m.try_pow(Exp::int(2)).unwrap();
    let s2 = s.try_pow(Exp::int(2)).unwrap();
    let joule_def = kg.try_mul(&m2).unwrap().try_div(&s2).unwrap();
    ureg.add_derived(DerivedDef::new("joule", "J", &joule_def).prefixes(&["si"]))
        .unwrap();
    let delta_deg_fahrenheit = ureg
        .add_derived(
            DerivedDef::new("delta_deg_Fahrenheit", "delta_degF", &kelvin).scale(5.0 / 9.0),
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

fn parse(c: &mut Criterion) {
    let ureg = mks();
    c.bench_function("parse kg*m^2/s^2", |b| {
        b.iter(|| ureg.parse(black_box("kg*m^2/s^2")).unwrap())
    });
}

fn try_mul_chain(c: &mut Criterion) {
    let ureg = mks();
    let kg = ureg.get("kg").unwrap();
    let m = ureg.get("m").unwrap();
    let s = ureg.get("s").unwrap();
    c.bench_function("try_mul kg*m^2/s^2", |b| {
        b.iter(|| {
            kg.try_mul(&m)
                .unwrap()
                .try_mul(&m)
                .unwrap()
                .try_div(&s)
                .unwrap()
                .try_div(&s)
                .unwrap()
        })
    });
}

fn unit_clone(c: &mut Criterion) {
    let ureg = mks();
    let joule = ureg.get("joule").unwrap();
    c.bench_function("clone joule", |b| {
        b.iter(|| black_box(&joule).clone());
    });
}

fn to_base(c: &mut Criterion) {
    let ureg = mks();
    let Unit::Delta(unit) = ureg.parse("kJ/(kg*K)").unwrap() else {
        panic!("kJ/(kg*K) is a delta unit");
    };
    c.bench_function("to_base kJ/(kg*K)", |b| {
        b.iter(|| black_box(&unit).to_base().unwrap());
    });
}

fn converter_to(c: &mut Criterion) {
    let ureg = mks();
    let km_per_h = ureg.parse("km/h").unwrap();
    let m_per_s = ureg.parse("m/s").unwrap();
    c.bench_function("converter_to km/h -> m/s", |b| {
        b.iter(|| {
            black_box(&km_per_h)
                .converter_to(black_box(&m_per_s))
                .unwrap()
        });
    });
}

fn apply(c: &mut Criterion) {
    let ureg = mks();
    let values: Vec<f64> = (0..1000).map(f64::from).collect();
    for (name, from, to) in [
        ("apply 1000 km -> m", "km", "m"),
        ("apply 1000 km/h -> m/s", "km/h", "m/s"),
        ("apply 1000 degC -> degF", "degC", "degF"),
    ] {
        let converter = ureg
            .parse(from)
            .unwrap()
            .converter_to(&ureg.parse(to).unwrap())
            .unwrap();
        let mut out = vec![0.0; values.len()];
        c.bench_function(name, |b| {
            b.iter(|| {
                for (o, &x) in out.iter_mut().zip(black_box(&values)) {
                    *o = converter.apply(x);
                }
                black_box(&out);
            });
        });
    }
}

criterion_group!(
    benches,
    parse,
    try_mul_chain,
    unit_clone,
    to_base,
    converter_to,
    apply
);
criterion_main!(benches);
