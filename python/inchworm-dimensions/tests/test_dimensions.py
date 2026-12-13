"""The public `inchworm_dimensions` package."""

import copy
from pathlib import Path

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


def test_defines_dimensions_from_dimensions_or_expressions(mechanics: DimensionRegistry):
    length, time = mechanics.parse("length"), mechanics.parse("time")
    acceleration = mechanics.add_derived("acceleration", length / time**2)
    assert acceleration == mechanics.parse("velocity / time")
    momentum = mechanics.add_derived("momentum", "mass * velocity")
    assert momentum == mechanics.parse("force * time")


def test_named_dimensionless_kinds_stay_apart(mechanics: DimensionRegistry):
    length = mechanics.parse("length")
    angle = mechanics.add_dimensionless("plane_angle", "length / length")
    strain = mechanics.add_dimensionless("strain", length / length)
    assert angle.compatibility(strain) == "partial"
    with pytest.raises(DimensionError, match="dimensionless"):
        mechanics.add_dimensionless("speed", "length / time")


def test_aliases_and_removal(mechanics: DimensionRegistry):
    mechanics.add_alias("speed", "velocity")
    assert mechanics.get("speed") == mechanics.get("velocity")
    mechanics.add_derived("momentum", "mass * velocity")
    with pytest.raises(DimensionError, match="momentum"):
        mechanics.remove("velocity")
    assert mechanics.remove("momentum") is not None
    assert mechanics.remove("velocity") == mechanics.parse("length / time")
    assert mechanics.remove("velocity") is None


MECHANICS_TOML = """
schema = 1

[registry]
name = "mechanics"
version = "1"

[base]
length = { symbol = "L" }
time = { symbol = "T" }

[derived]
velocity = { definition = "length / time" }
"""


def test_loads_toml_definitions(tmp_path: Path):
    from_text = DimensionRegistry.from_toml(MECHANICS_TOML)
    assert from_text.name == "mechanics"
    assert from_text.parse("velocity") == from_text.parse("length / time")
    path = tmp_path / "mechanics.toml"
    path.write_text(MECHANICS_TOML)
    assert DimensionRegistry.from_toml_file(path).get("velocity") is not None
    assert DimensionRegistry.from_toml_file(str(path)).get("velocity") is not None
    with pytest.raises(DimensionError, match="definition file"):
        DimensionRegistry.from_toml("schema = ")
    missing = tmp_path / "missing.toml"
    with pytest.raises(FileNotFoundError) as raised:
        DimensionRegistry.from_toml_file(missing)
    assert raised.value.filename == str(missing)


def test_immutable_values_copy_as_themselves(mechanics: DimensionRegistry):
    rule = CompatRule.all_partial()
    for value in [mechanics.parse("velocity"), rule, CompatPolicy(rule)]:
        assert copy.copy(value) is value
        assert copy.deepcopy(value) is value
