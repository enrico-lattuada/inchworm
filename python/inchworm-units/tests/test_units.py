"""The public `inchworm_units` package."""

import pytest

from inchworm_dimensions import CompatPolicy, CompatRule, DimensionError, DimensionRegistry
from inchworm_units import Unit, UnitError, UnitRegistry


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


def test_classes_are_the_core_classes():
    import inchworm_core.units as core

    assert Unit is core.Unit
    assert UnitRegistry is core.UnitRegistry


def test_types_report_the_public_package():
    assert Unit.__module__ == "inchworm_units"
    assert UnitError.__module__ == "inchworm_units"
    assert UnitError.__name__ == "UnitError"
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
