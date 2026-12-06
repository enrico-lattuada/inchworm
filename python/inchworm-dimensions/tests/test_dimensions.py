"""The public `inchworm_dimensions` package."""

import pytest

from inchworm_dimensions import (
    CompatPolicy,
    CompatRule,
    Dimension,
    DimensionError,
    DimensionRegistry,
)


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


def test_algebra_builds_derived_dimensions(mechanics: DimensionRegistry):
    length, time = mechanics.parse("length"), mechanics.parse("time")
    assert length / time == mechanics.parse("velocity")
    assert length**2 == mechanics.parse("length^2")


def test_equal_dimensions_hash_equally(mechanics: DimensionRegistry):
    velocity = mechanics.get("velocity")
    assert {velocity, mechanics.parse("length / time")} == {velocity}


def test_str_and_repr(mechanics: DimensionRegistry):
    velocity = mechanics.parse("length / time")
    assert str(velocity) == "length·time^-1"
    assert repr(velocity) == "Dimension('length·time^-1')"


def test_compatibility(mechanics: DimensionRegistry):
    velocity = mechanics.parse("velocity")
    assert velocity.compatibility(mechanics.parse("length / time")) == "full"
    assert velocity.compatibility(mechanics.parse("force")) == "incompatible"


def test_unknown_names_are_none_or_errors(mechanics: DimensionRegistry):
    assert mechanics.get("charge") is None
    with pytest.raises(DimensionError, match="charge"):
        mechanics.parse("charge / time")


def test_classes_are_the_core_classes():
    import inchworm_core.dimensions as core

    assert Dimension is core.Dimension
    assert DimensionRegistry is core.DimensionRegistry


def test_types_report_the_public_package():
    assert Dimension.__module__ == "inchworm_dimensions"
    assert DimensionError.__module__ == "inchworm_dimensions"
    assert DimensionError.__name__ == "DimensionError"
    assert issubclass(DimensionError, ValueError)
    assert CompatPolicy.__module__ == "inchworm_dimensions"
    assert CompatRule.__module__ == "inchworm_dimensions"


def test_standard_registry_has_the_isq_bases():
    standard = DimensionRegistry.standard()
    assert standard.name == "standard"
    for name in ["length", "mass", "time", "electric_current", "temperature"]:
        assert standard.get(name) is not None, name


def test_a_policy_permits_the_pairs_of_its_rules():
    standard = DimensionRegistry.standard()
    angular_velocity, frequency = standard.parse("angular_velocity"), standard.parse("frequency")
    length, time = standard.parse("length"), standard.parse("time")
    strict = CompatPolicy()
    assert not strict.permits(angular_velocity, frequency)
    assert strict.permits(frequency, standard.parse("1 / time"))

    pair = strict.allow(CompatRule.pair(angular_velocity, frequency))
    assert pair.permits(frequency, angular_velocity)
    assert strict.rules == []
    assert len(pair.rules) == 1
    assert CompatPolicy(CompatRule.all_partial()).permits(angular_velocity, frequency)
    assert not CompatPolicy(CompatRule.all_partial()).permits(length, time)


def test_policy_reprs():
    standard = DimensionRegistry.standard()
    rule = CompatRule.pair(standard.parse("angular_velocity"), standard.parse("frequency"))
    assert repr(rule) == "CompatRule.pair(Dimension('angular_velocity'), Dimension('frequency'))"
    assert repr(CompatPolicy(rule, CompatRule.all_partial())) == (
        f"CompatPolicy({rule!r}, CompatRule.all_partial())"
    )
