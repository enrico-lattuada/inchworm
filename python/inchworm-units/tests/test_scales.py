"""Scales: a unit and the position of its zero, defined in a registry."""

import copy

import pytest

from inchworm_dimensions import DimensionRegistry
from inchworm_units import Scale, UnitError, UnitRegistry


@pytest.fixture
def heights() -> UnitRegistry:
    """Meter, foot and second, with three scales: `altitude` in m, `above_airfield` in ft with
    its zero at 250 on `altitude`, and `road_position` in m, related to neither."""
    dims = DimensionRegistry("heights")
    length, time = dims.add_base("length"), dims.add_base("time")
    ureg = UnitRegistry("heights", dims)
    m = ureg.add_base("meter", "m", length)
    ureg.add_base("second", "s", time)
    ft = ureg.add_derived("foot", "ft", m, factor=0.3048)
    altitude = ureg.add_scale("altitude", "alt", m, aliases=["elevation"])
    ureg.add_scale("above_airfield", "aal", ft, reference=altitude, zero=250.0)
    ureg.add_scale("road_position", "pos", m)
    return ureg


def test_a_root_scale_has_a_zero_of_its_own(heights: UnitRegistry):
    altitude = heights.parse_scale("altitude")
    assert (altitude.name, altitude.symbol) == ("altitude", "alt")
    assert altitude.unit == heights.parse("m")
    assert altitude.dimension == heights.parse("m").dimension
    assert altitude.is_root
    assert altitude.reference is None
    assert altitude.zero is None


def test_a_scale_places_its_zero_on_a_reference(heights: UnitRegistry):
    above_airfield = heights.parse_scale("aal")
    assert above_airfield.unit == heights.parse("ft")
    assert not above_airfield.is_root
    assert above_airfield.reference == heights.parse_scale("alt")
    assert above_airfield.zero == 250.0


def test_reference_and_zero_go_together(heights: UnitRegistry):
    m, altitude = heights.parse("m"), heights.parse_scale("alt")
    with pytest.raises(UnitError, match="`reference` and no `zero`"):
        heights.add_scale("above_tower", "twr", m, reference=altitude)
    with pytest.raises(UnitError, match="`zero` and no `reference`"):
        heights.add_scale("above_tower", "twr", m, zero=100.0)
    assert heights.scale("above_tower") is None


def test_a_scale_takes_no_unit_of_another_kind_than_its_reference(heights: UnitRegistry):
    with pytest.raises(UnitError, match="`time` and `length`"):
        heights.add_scale(
            "since_noon", "noon", heights.parse("s"), reference=heights.parse_scale("alt"), zero=0.0
        )
    assert heights.scale("since_noon") is None


def test_a_scale_takes_no_point_unit(heights: UnitRegistry):
    above_floor = heights.add_point("above_floor", "flr", heights.parse("m"), 3.0)
    with pytest.raises(UnitError, match=r"`UnitRegistry\.add_scale` takes units of differences"):
        heights.add_scale("ceiling_height", "clg", above_floor)


def test_finds_a_scale_by_name_symbol_or_alias(heights: UnitRegistry):
    altitude = heights.parse_scale("altitude")
    for ident in ["altitude", "alt", "elevation"]:
        assert heights.scale(ident) == altitude
        assert heights.parse_scale(ident) == altitude


def test_looks_among_scales_only(heights: UnitRegistry):
    assert heights.scale("m") is None
    assert heights.get("alt") is None
    with pytest.raises(UnitError, match="is a unit"):
        heights.parse_scale("m")
    with pytest.raises(UnitError, match="is a unit"):
        heights.parse_scale("m/s")
    with pytest.raises(UnitError, match="unknown scale"):
        heights.parse_scale("depth")


def test_converts_between_related_scales(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    assert aal.is_related_to(alt)
    # The zero of `aal` is at 250 alt, and 1000 ft are 304.8 m.
    assert aal.converter_to(alt).apply(1000.0) == pytest.approx(554.8)
    assert alt.converter_to(aal).apply(554.8) == pytest.approx(1000.0)
    assert not aal.converter_to(alt).is_linear


def test_unrelated_scales_do_not_convert(heights: UnitRegistry):
    alt, pos = heights.parse_scale("alt"), heights.parse_scale("pos")
    assert not alt.is_related_to(pos)
    with pytest.raises(UnitError, match="cannot relate scales `alt` and `pos`"):
        alt.converter_to(pos)


def test_removes_a_scale_without_breaking_earlier_values(heights: UnitRegistry):
    with pytest.raises(UnitError, match="above_airfield"):
        heights.remove_scale("altitude")
    aal = heights.parse_scale("aal")
    assert heights.remove_scale("aal") == aal
    assert heights.scale("aal") is None
    assert heights.remove_scale("aal") is None
    assert aal.converter_to(heights.parse_scale("alt")).apply(0.0) == pytest.approx(250.0)


def test_scales_are_equal_by_registration(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    assert alt == heights.parse_scale("altitude")
    assert hash(alt) == hash(heights.parse_scale("altitude"))
    assert alt != heights.parse_scale("pos")
    assert alt != heights.parse("m")


def test_shows_its_symbol(heights: UnitRegistry):
    aal = heights.parse_scale("above_airfield")
    assert str(aal) == "aal"
    assert repr(aal) == "Scale('aal')"


def test_copies_are_the_same_scale(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    assert copy.copy(alt) is alt
    assert copy.deepcopy(alt) is alt


def test_loads_scales_from_toml(heights: UnitRegistry):
    ureg = UnitRegistry.from_toml(
        """
        schema = 1

        [registry]
        name = "heights"
        version = "1"

        [base]
        meter = { symbol = "m", dimension = "length" }

        [scale]
        altitude = { symbol = "alt", unit = "m" }
        above_tower = { symbol = "twr", unit = "m", reference = "altitude", zero = 280.48 }
        """,
        heights.dims,
    )
    above_tower = ureg.parse_scale("twr")
    assert isinstance(above_tower, Scale)
    assert above_tower.reference == ureg.parse_scale("alt")
    assert above_tower.zero == 280.48
