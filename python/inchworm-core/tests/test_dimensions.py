"""The dimensions layer of the compiled core."""

import pytest

from inchworm_core.dimensions import Dimension, DimensionError, DimensionRegistry


@pytest.fixture
def mechanics() -> DimensionRegistry:
    """A registry with length, mass and time, and the derived velocity and force."""
    registry = DimensionRegistry("mechanics")
    registry.add_base("length", "L")
    registry.add_base("mass", "M")
    registry.add_base("time", "T")
    registry.add_derived("velocity", "length / time")
    registry.add_derived("force", "mass * length / time^2")
    return registry


def test_algebra_builds_derived_dimensions(mechanics: DimensionRegistry) -> None:
    length, time = mechanics.get("length"), mechanics.get("time")
    assert length / time == mechanics.get("velocity")
    assert length**2 == mechanics.parse("length^2")


def test_equal_dimensions_hash_equally(mechanics: DimensionRegistry) -> None:
    velocity = mechanics.get("velocity")
    assert {velocity, mechanics.parse("length / time")} == {velocity}


def test_str_and_repr(mechanics: DimensionRegistry) -> None:
    velocity = mechanics.parse("length / time")
    assert str(velocity) == "length·time^-1"
    assert repr(velocity) == "Dimension('length·time^-1')"


def test_compatibility(mechanics: DimensionRegistry) -> None:
    velocity = mechanics.get("velocity")
    assert velocity.compatibility(mechanics.parse("length / time")) == "full"
    assert velocity.compatibility(mechanics.get("force")) == "incompatible"


def test_unknown_names_are_none_or_errors(mechanics: DimensionRegistry) -> None:
    assert mechanics.get("charge") is None
    with pytest.raises(DimensionError, match="charge"):
        mechanics.parse("charge / time")


def test_types_report_the_public_package() -> None:
    assert Dimension.__module__ == "inchworm_dimensions"
    assert DimensionError.__module__ == "inchworm_dimensions"
    assert issubclass(DimensionError, ValueError)


def test_standard_registry_has_the_isq_bases() -> None:
    standard = DimensionRegistry.standard()
    assert standard.name == "standard"
    for name in ["length", "mass", "time", "electric_current", "temperature"]:
        assert standard.get(name) is not None, name
