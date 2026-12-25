"""Defining units: a registry built from scratch, the standard one extended, and TOML."""

from pathlib import Path

import pytest

from inchworm_dimensions import DimensionRegistry
from inchworm_units import UnitError, UnitRegistry


@pytest.fixture
def mechanics() -> UnitRegistry:
    """Meter with SI prefixes, kilogram as the prefixed base of gram, second, kelvin, newton,
    and degree Celsius on a kelvin scale."""
    dims = DimensionRegistry("mechanics")
    length, mass = dims.add_base("length"), dims.add_base("mass")
    time, temperature = dims.add_base("time"), dims.add_base("temperature")
    ureg = UnitRegistry("mechanics", dims)
    ureg.add_prefix("kilo", "k", 1e3, "si")
    ureg.add_prefix("centi", "c", 1e-2, "si")
    m = ureg.add_base("meter", "m", length, prefixes=["si"], aliases=["metre"])
    kg = ureg.add_base("gram", "g", mass, prefixes=["si"], prefixed="kilo")
    s = ureg.add_base("second", "s", time)
    kelvin = ureg.add_base("kelvin", "K", temperature)
    ureg.add_derived("newton", "N", kg * m / s**2, prefixes=["si"])
    ureg.add_point("degree_Celsius", "degC", kelvin, 273.15, aliases=["celsius"])
    return ureg


def converts(ureg: UnitRegistry, value: float, source: str, target: str) -> float:
    return ureg.parse(source).converter_to(ureg.parse(target)).apply(value)


def test_builds_a_registry_from_scratch(mechanics: UnitRegistry):
    assert mechanics.parse("kilometre") == mechanics.parse("km")
    assert converts(mechanics, 1.0, "km", "cm") == pytest.approx(100_000.0)
    assert converts(mechanics, 1.0, "kg", "g") == pytest.approx(1000.0)
    assert converts(mechanics, 1.0, "kN", "kg*m/s^2") == pytest.approx(1000.0)
    assert converts(mechanics, 0.0, "celsius", "K") == pytest.approx(273.15)


def test_derived_units_from_units_or_expressions(mechanics: UnitRegistry):
    joule = mechanics.add_derived("joule", "J", "N m")
    assert joule.dimension == mechanics.parse("kg*m^2/s^2").dimension
    furlong = mechanics.add_derived("furlong", "fur", "201.168 m")
    mile = mechanics.add_derived("mile", "mi", furlong, factor=8)
    assert converts(mechanics, 1.0, "mi", "km") == pytest.approx(1.609344)
    assert mile == mechanics.parse("mi")


def test_extends_the_standard_registry():
    ureg = UnitRegistry.standard()
    ureg.add_derived("furlong", "fur", "201.168 m")
    assert converts(ureg, 1.0, "fur", "ft") == pytest.approx(660.0)


def test_removes_units_without_breaking_earlier_values(mechanics: UnitRegistry):
    with pytest.raises(UnitError, match="newton"):
        mechanics.remove("meter")
    newton = mechanics.parse("N")
    assert mechanics.remove("N") == newton
    assert mechanics.remove("newton") is None
    assert mechanics.get("N") is None
    assert newton.converter_to(mechanics.parse("kg*m/s^2")).apply(2.0) == pytest.approx(2.0)


def test_definition_errors(mechanics: UnitRegistry):
    length = mechanics.parse("m").dimension
    celsius = mechanics.parse("degC")
    with pytest.raises(UnitError, match="already defined"):
        mechanics.add_base("meter2", "m", length)
    with pytest.raises(UnitError, match="point unit"):
        mechanics.add_point("degree_Fahrenheit", "degF", celsius, 32.0)
    with pytest.raises(UnitError, match="point unit"):
        mechanics.add_derived("double_celsius", "ddegC", celsius, factor=2)
    with pytest.raises(UnitError, match="unknown unit"):
        mechanics.add_derived("thing", "thing", "2 foo")
    with pytest.raises(TypeError):
        mechanics.add_base("inch", "in", length, prefixes="si")  # type: ignore[arg-type]


MECHANICS_UNITS_TOML = """
schema = 1

[registry]
name = "mechanics"
version = "1"

[prefix.si]
kilo = { symbol = "k", factor = 1e3 }

[base]
meter = { symbol = "m", dimension = "length", prefixes = ["si"] }
second = { symbol = "s", dimension = "time" }

[derived]
hour = { symbol = "h", definition = "3600 s" }
"""


def dims() -> DimensionRegistry:
    registry = DimensionRegistry("mechanics")
    registry.add_base("length")
    registry.add_base("time")
    return registry


def test_loads_toml_definitions(tmp_path: Path):
    ureg = UnitRegistry.from_toml(MECHANICS_UNITS_TOML, dims())
    assert converts(ureg, 36.0, "km/h", "m/s") == pytest.approx(10.0)
    path = tmp_path / "units.toml"
    path.write_text(MECHANICS_UNITS_TOML)
    assert UnitRegistry.from_toml_file(path, dims()).get("h") is not None
    with pytest.raises(UnitError, match="definition file"):
        UnitRegistry.from_toml("schema = ", dims())
    missing = tmp_path / "missing.toml"
    with pytest.raises(FileNotFoundError) as raised:
        UnitRegistry.from_toml_file(missing, dims())
    assert raised.value.filename == str(missing)
