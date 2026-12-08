"""The public `inchworm_units` package."""

import copy

import pytest

from inchworm_dimensions import CompatPolicy, CompatRule, DimensionError, DimensionRegistry
from inchworm_units import System, Unit, UnitError, UnitRegistry


@pytest.fixture(scope="module")
def standard() -> UnitRegistry:
    return UnitRegistry.standard()


def test_converts_between_units(standard: UnitRegistry):
    km, m = standard.parse("km"), standard.parse("m")
    assert km.converter_to(m).apply(5.0) == 5000.0
    assert km.converter_to(m).is_linear


def test_converts_readings(standard: UnitRegistry):
    converter = standard.parse("°C").converter_to(standard.parse("°F"))
    assert converter.apply(100.0) == pytest.approx(212.0)
    assert not converter.is_linear


def test_algebra_and_dimension(standard: UnitRegistry):
    velocity = standard.parse("m") / standard.parse("s")
    assert velocity == standard.parse("m/s")
    assert str(velocity) == "m/s"
    assert repr(velocity) == "Unit('m/s')"
    assert velocity.dimension == standard.dims.parse("length / time")


def test_rejects_unknown_and_incompatible_units(standard: UnitRegistry):
    assert standard.get("parsec") is None
    with pytest.raises(UnitError, match="parsec"):
        standard.parse("parsec")
    with pytest.raises(UnitError):
        standard.parse("m").converter_to(standard.parse("s"))


def test_shares_the_dimension_registry():
    dims = DimensionRegistry("mine")
    length = dims.add_base("length")
    units = UnitRegistry("mine", dims)
    assert units.dims.get("length") == length
    with pytest.raises(DimensionError, match="shared"):
        dims.add_base("time")
    with pytest.raises(DimensionError, match="shared"):
        dims.remove("length")


def test_classes_are_the_core_classes():
    import inchworm_core.units as core

    assert Unit is core.Unit
    assert UnitRegistry is core.UnitRegistry


def test_types_report_the_public_package():
    assert Unit.__module__ == "inchworm_units"
    assert UnitError.__module__ == "inchworm_units"
    assert UnitError.__name__ == "UnitError"
    assert System.__module__ == "inchworm_units"
    assert issubclass(UnitError, ValueError)


def test_dimension_errors_raise_dimension_error():
    m = UnitRegistry.standard().parse("m")
    with pytest.raises(DimensionError, match="overflow"):
        (m**2**62) ** 2


def test_converts_partially_compatible_units_only_under_a_policy(standard: UnitRegistry):
    rad_per_s, per_s = standard.parse("rad/s"), standard.parse("1/s")
    with pytest.raises(UnitError, match="partially compatible"):
        rad_per_s.converter_to(per_s)
    policy = CompatPolicy(CompatRule.pair(rad_per_s.dimension, per_s.dimension))
    assert rad_per_s.converter_to(per_s, policy=policy).apply(2.0) == 2.0


def test_standard_systems(standard: UnitRegistry):
    cgs = standard.system("CGS")
    assert cgs is not None
    assert repr(cgs) == "System('CGS')"
    assert cgs.units == [standard.parse("cm"), standard.parse("g"), standard.parse("s")]
    assert standard.parse("erg") in cgs.preferred
    assert standard.system("nope") is None
    default = standard.default_system
    assert default is not None and default.name == "SI"


def test_a_system_reduces_units_to_its_own(standard: UnitRegistry):
    road = System("road", units=[standard.parse("km"), standard.parse("h")])
    factor, unit = road.reduce(standard.parse("m/s"))
    assert unit == standard.parse("km/h")
    assert factor == pytest.approx(3.6)


def test_a_system_finds_preferred_units_by_exact_dimension(standard: UnitRegistry):
    si = standard.system("SI")
    assert si is not None
    joule = standard.parse("J")
    assert si.preferred_for(standard.parse("kg*m^2/s^2").dimension) == joule
    assert si.preferred_for(standard.parse("N*m/rad").dimension) is None


def test_adds_systems_and_sets_the_default():
    ureg = UnitRegistry.standard()
    road = System("road", units=[ureg.parse("km"), ureg.parse("h")])
    ureg.add_system(road)
    found = ureg.system("road")
    assert found is not None and found.units == road.units
    ureg.set_default_system("road")
    default = ureg.default_system
    assert default is not None and default.name == "road"


def test_invalid_systems_raise_unit_error():
    ureg = UnitRegistry.standard()
    m, km = ureg.parse("m"), ureg.parse("km")
    with pytest.raises(UnitError, match="already defined"):
        ureg.add_system(System("CGS"))
    with pytest.raises(UnitError, match="irreducible"):
        ureg.add_system(System("bad", units=[m / ureg.parse("s")]))
    with pytest.raises(UnitError, match="same dimension"):
        ureg.add_system(System("bad", units=[m, km]))
    with pytest.raises(UnitError, match="unknown system"):
        ureg.set_default_system("nope")


def test_systems_take_units_of_differences(standard: UnitRegistry):
    celsius = standard.parse("°C")
    with pytest.raises(UnitError, match="point unit"):
        System("bad", units=[celsius])
    cgs = standard.system("CGS")
    assert cgs is not None
    with pytest.raises(UnitError, match="point unit"):
        cgs.reduce(celsius)


def test_immutable_values_copy_as_themselves(standard: UnitRegistry):
    meter = standard.parse("m")
    for value in [meter, meter.converter_to(standard.parse("km")), standard.system("CGS")]:
        assert copy.copy(value) is value
        assert copy.deepcopy(value) is value
