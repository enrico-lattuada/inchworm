"""`ScaleValue`: a magnitude on a scale."""

import copy
from fractions import Fraction

import numpy as np
import pytest

from inchworm_quantities import Quantity, QuantityError, Scale, ScaleValue, UnitError, UnitRegistry


def test_holds_a_magnitude_and_a_scale(heights: UnitRegistry):
    altitude = heights.parse_scale("alt")
    value = ScaleValue(1500, altitude)
    assert value.magnitude == 1500.0
    assert isinstance(value.magnitude, float)
    assert value.scale == altitude
    assert isinstance(value.scale, Scale)


def test_keeps_a_magnitude_that_is_not_a_float(heights: UnitRegistry):
    altitude = heights.parse_scale("alt")
    exact = ScaleValue(Fraction(1, 2), altitude)
    assert exact.magnitude == Fraction(1, 2)
    assert isinstance(exact.magnitude, Fraction)
    readings = np.array([0.0, 1000.0])
    assert ScaleValue(readings, altitude).magnitude is readings


@pytest.mark.parametrize("magnitude", ["1500", None, [0.0, 1000.0]])
def test_refuses_what_is_no_magnitude(heights: UnitRegistry, magnitude: object):
    with pytest.raises(TypeError, match="a magnitude must be a number or an array"):
        ScaleValue(magnitude, heights.parse_scale("alt"))  # type: ignore[arg-type]


def test_a_quantity_is_no_magnitude_of_a_value(heights: UnitRegistry):
    height = Quantity(1500, heights.parse("m"))
    with pytest.raises(TypeError, match="from_scale_zero"):
        ScaleValue(height, heights.parse_scale("alt"))


def test_a_value_is_no_magnitude(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    with pytest.raises(TypeError, match="cannot be a value on a scale"):
        ScaleValue(value, heights.parse_scale("aal"))  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="cannot be a value on a scale"):
        Quantity(value, heights.parse("m"))  # type: ignore[arg-type]


def test_a_scale_name_resolves_in_the_default_registry(heights_by_default: UnitRegistry):
    altitude = heights_by_default.parse_scale("altitude")
    for name in ["altitude", "alt", "elevation"]:
        assert ScaleValue(1500, name).scale == altitude
    assert ScaleValue(1000, "aal").to("alt").scale == altitude
    height = Quantity(1500, "m")
    assert ScaleValue.from_scale_zero(height, "alt").scale == altitude


def test_a_unit_name_is_not_a_scale_name(heights_by_default: UnitRegistry):
    with pytest.raises(UnitError, match="`m` is a unit"):
        ScaleValue(1500, "m")
    with pytest.raises(UnitError, match="unknown scale `depth`"):
        ScaleValue(1500, "depth")
    with pytest.raises(TypeError):
        ScaleValue(1500, heights_by_default.parse("m"))  # type: ignore[arg-type]


def test_parses_a_magnitude_and_a_scale_name(heights: UnitRegistry):
    value = ScaleValue.parse("1500 alt", registry=heights)
    assert value.magnitude == 1500.0
    assert value.scale == heights.parse_scale("alt")
    with pytest.raises(QuantityError, match="no scale name"):
        ScaleValue.parse("1500", registry=heights)
    with pytest.raises(UnitError, match="`m` is a unit"):
        ScaleValue.parse("1500 m", registry=heights)
    with pytest.raises(UnitError, match="unknown scale `depth`"):
        ScaleValue.parse("1500 depth", registry=heights)
    with pytest.raises(QuantityError, match="magnitude"):
        ScaleValue.parse("high alt", registry=heights)


def test_parses_in_the_default_registry(heights_by_default: UnitRegistry):
    assert ScaleValue.parse("1500 elevation").scale == heights_by_default.parse_scale("alt")


def test_reads_a_value_on_a_related_scale(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    # The zero of `aal` is at 250 alt, and 1000 ft are 304.8 m.
    on_altitude = ScaleValue(1000, aal).to(alt)
    assert on_altitude.magnitude == pytest.approx(554.8)
    assert on_altitude.scale == alt
    back = on_altitude.to(aal)
    assert back.magnitude == pytest.approx(1000.0)
    assert back.scale == aal


def test_reads_an_array_on_a_related_scale(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    on_altitude = ScaleValue(np.array([0.0, 1000.0]), aal).to(alt)
    np.testing.assert_allclose(on_altitude.magnitude, [250.0, 554.8])
    assert on_altitude.scale == alt


def test_the_same_scale_leaves_the_magnitude_as_it_is(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    exact = ScaleValue(Fraction(1, 2), alt).to(alt)
    assert isinstance(exact.magnitude, Fraction)


def test_does_not_read_a_value_on_an_unrelated_scale(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    with pytest.raises(UnitError, match="cannot relate scales `alt` and `pos`"):
        value.to(heights.parse_scale("pos"))


def test_to_takes_no_policy(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    with pytest.raises(TypeError, match="policy"):
        ScaleValue(1500, alt).to(alt, policy=None)  # type: ignore[call-arg]


def test_places_a_quantity_from_the_zero_of_a_scale(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    value = ScaleValue.from_scale_zero(Quantity(304.8, heights.parse("m")), aal)
    assert value.magnitude == pytest.approx(1000.0)
    assert value.scale == aal
    # Where the zero of `aal` is placed plays no part: the same quantity from the zero of `alt`.
    assert ScaleValue.from_scale_zero(Quantity(304.8, heights.parse("m")), alt).magnitude == 304.8


def test_places_an_array_from_the_zero_of_a_scale(heights: UnitRegistry):
    heights_above = Quantity(np.array([0.0, 304.8]), heights.parse("m"))
    value = ScaleValue.from_scale_zero(heights_above, heights.parse_scale("aal"))
    np.testing.assert_allclose(value.magnitude, [0.0, 1000.0])


def test_from_the_zero_takes_a_quantity_of_the_scale_s_kind(heights: UnitRegistry):
    aal = heights.parse_scale("aal")
    with pytest.raises(UnitError, match="`time` and `length`"):
        ScaleValue.from_scale_zero(Quantity(5, heights.parse("s")), aal)
    with pytest.raises(TypeError):
        ScaleValue.from_scale_zero(304.8, aal)  # type: ignore[arg-type]


def test_gives_the_quantity_since_the_zero_of_its_scale(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    value = ScaleValue(1000, aal)
    since_airfield = value.since_scale_zero()
    assert isinstance(since_airfield, Quantity)
    assert since_airfield == Quantity(1000, heights.parse("ft"))
    # Each scale has its own zero: the same value is another quantity from the zero of `alt`.
    since_sea_level = value.to(alt).since_scale_zero()
    assert since_sea_level.unit == heights.parse("m")
    assert since_sea_level.magnitude == pytest.approx(554.8)


def test_an_array_since_the_zero_of_its_scale(heights: UnitRegistry):
    since = ScaleValue(np.array([0.0, 1000.0]), heights.parse_scale("aal")).since_scale_zero()
    assert since.unit == heights.parse("ft")
    np.testing.assert_array_equal(since.magnitude, [0.0, 1000.0])


def test_text_forms(heights: UnitRegistry):
    aal = heights.parse_scale("above_airfield")
    value = ScaleValue(1000.5, aal)
    assert str(value) == "1000.5 aal"
    assert repr(value) == "ScaleValue('1000.5 aal')"
    assert f"{value:.2f}" == "1000.50 aal"
    assert f"{value}" == str(value)
    assert repr(ScaleValue(Fraction(1, 2), aal)) == "ScaleValue(Fraction(1, 2), 'aal')"
    assert str(ScaleValue(np.array([0.0, 1.5]), aal)) == "[0.  1.5] aal"


def test_text_is_read_back_by_parse(heights: UnitRegistry):
    value = ScaleValue(0.1 + 0.2, heights.parse_scale("aal"))
    read = ScaleValue.parse(str(value), registry=heights)
    assert read.magnitude == value.magnitude
    assert read.scale == value.scale


def test_copies_as_itself_with_a_float_magnitude(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    assert copy.copy(value) is value
    assert copy.deepcopy(value) is value


def test_copies_an_array_magnitude(heights: UnitRegistry):
    value = ScaleValue(np.array([0.0, 1000.0]), heights.parse_scale("alt"))
    for copied in [copy.copy(value), copy.deepcopy(value)]:
        assert copied is not value
        assert copied.magnitude is not value.magnitude
        np.testing.assert_array_equal(copied.magnitude, value.magnitude)
        assert copied.scale == value.scale


def test_numpy_ufuncs_take_no_value_on_a_scale(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    with pytest.raises(TypeError, match="does not support ufuncs"):
        np.add(np.array([1.0, 2.0]), value)
    with pytest.raises(TypeError, match="does not support ufuncs"):
        np.equal(value, value)
    with pytest.raises(TypeError, match="does not support ufuncs"):
        np.add(Quantity(1, heights.parse("m")), value)


def test_reports_the_public_package():
    assert ScaleValue.__module__ == "inchworm_quantities"
