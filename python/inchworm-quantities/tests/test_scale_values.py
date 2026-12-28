"""`ScaleValue`: a magnitude on a scale."""

import copy
from collections.abc import Callable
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


def test_a_quantity_moves_a_value_along_its_scale(heights: UnitRegistry):
    aal = heights.parse_scale("aal")
    value = ScaleValue(1000, aal)
    climb = Quantity(304.8, heights.parse("m"))
    # 304.8 m are 1000 ft: the quantity is converted to the unit of the scale.
    for moved in [value + climb, climb + value]:
        assert isinstance(moved, ScaleValue)
        assert moved.magnitude == pytest.approx(2000.0)
        assert moved.scale == aal
    lowered = value - climb
    assert isinstance(lowered, ScaleValue)
    assert lowered.magnitude == pytest.approx(0.0, abs=1e-9)
    assert lowered.scale == aal


def test_a_quantity_moves_an_array_of_values(heights: UnitRegistry):
    aal, m = heights.parse_scale("aal"), heights.parse("m")
    values = ScaleValue(np.array([0.0, 1000.0]), aal)
    climb = Quantity(304.8, m)
    for moved in [values + climb, climb + values]:
        np.testing.assert_allclose(moved.magnitude, [1000.0, 2000.0])
        assert moved.scale == aal
    np.testing.assert_allclose((values - climb).magnitude, [-1000.0, 0.0], atol=1e-9)
    # One value moved by an array of quantities is an array of values.
    climbs = Quantity(np.array([0.0, 304.8]), m)
    for moved in [ScaleValue(1000, aal) + climbs, climbs + ScaleValue(1000, aal)]:
        np.testing.assert_allclose(moved.magnitude, [1000.0, 2000.0])
        assert moved.scale == aal


def test_a_shift_keeps_a_magnitude_that_is_not_a_float(heights: UnitRegistry):
    alt, m = heights.parse_scale("alt"), heights.parse("m")
    moved = ScaleValue(Fraction(1, 2), alt) + Quantity(Fraction(1, 4), m)
    assert moved.magnitude == Fraction(3, 4)
    assert isinstance(moved.magnitude, Fraction)


def test_a_shift_takes_a_quantity_of_the_scale_s_kind(heights: UnitRegistry):
    value = ScaleValue(1000, heights.parse_scale("aal"))
    wait = Quantity(5, heights.parse("s"))
    with pytest.raises(UnitError, match="`time` and `length`"):
        _ = value + wait
    with pytest.raises(UnitError, match="`time` and `length`"):
        _ = wait + value
    with pytest.raises(UnitError, match="`time` and `length`"):
        _ = value - wait


def test_two_values_subtract_to_a_quantity(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    top, airfield = ScaleValue(554.8, alt), ScaleValue(0, aal)
    # The zero of `aal` is at 250 alt: the other value is read on the left one's scale first.
    climb = top - airfield
    assert isinstance(climb, Quantity)
    assert climb.unit == heights.parse("m")
    assert climb.magnitude == pytest.approx(304.8)
    descent = airfield - top
    assert descent.unit == heights.parse("ft")
    assert descent.magnitude == pytest.approx(-1000.0)


def test_arrays_of_values_subtract_to_an_array_of_quantities(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    tops = ScaleValue(np.array([250.0, 554.8]), alt)
    climbs = tops - ScaleValue(0, aal)
    assert climbs.unit == heights.parse("m")
    np.testing.assert_allclose(climbs.magnitude, [0.0, 304.8], atol=1e-9)
    descents = ScaleValue(0, aal) - tops
    assert descents.unit == heights.parse("ft")
    np.testing.assert_allclose(descents.magnitude, [0.0, -1000.0], atol=1e-9)


def test_values_on_unrelated_scales_do_not_subtract(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    with pytest.raises(UnitError, match="cannot relate scales"):
        _ = value - ScaleValue(3, heights.parse_scale("pos"))


def test_values_have_no_other_arithmetic(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    value, other = ScaleValue(1500, alt), ScaleValue(250, alt)
    height = Quantity(100, heights.parse("m"))
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = value + other  # type: ignore[operator]
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = height - value  # type: ignore[operator]
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = value + 5  # type: ignore[operator]
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = 5 + value  # type: ignore[operator]
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = value - 5  # type: ignore[operator]
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = value * 2  # type: ignore[operator]
    with pytest.raises(TypeError, match="unsupported operand"):
        _ = height * value  # type: ignore[operator]
    with pytest.raises(TypeError, match="bad operand"):
        _ = -value  # type: ignore[operator]


def test_python_operators_with_a_numpy_array_take_no_value(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    numbers = np.array([1.0, 2.0])
    with pytest.raises(TypeError):
        _ = numbers + value
    with pytest.raises(TypeError):
        _ = value + numbers
    with pytest.raises(TypeError):
        _ = numbers - value


def test_adding_in_place_gives_a_new_value(heights: UnitRegistry):
    aal = heights.parse_scale("aal")
    value = start = ScaleValue(1000, aal)
    value += Quantity(1000, heights.parse("ft"))
    assert value.magnitude == 2000.0
    value -= Quantity(500, heights.parse("ft"))
    assert value.magnitude == 1500.0
    assert value.scale == aal
    assert start.magnitude == 1000.0


def test_two_values_have_no_equality(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    value, same = ScaleValue(1000, aal), ScaleValue(1000, aal)
    with pytest.raises(TypeError, match=r"no `==`.*is_close.*physical_cmp"):
        _ = value == same
    with pytest.raises(TypeError, match=r"no `!=`.*is_close.*physical_cmp"):
        _ = value != same
    # Not even with itself: the answer does not depend on the operands.
    itself = value
    with pytest.raises(TypeError, match="no `==`"):
        _ = value == itself
    with pytest.raises(TypeError, match="no `==`"):
        _ = value == ScaleValue(554.8, alt)
    with pytest.raises(TypeError, match="no `==`"):
        _ = ScaleValue(np.array([0.0, 1000.0]), aal) == ScaleValue(np.array([0.0, 1000.0]), aal)


def test_a_value_equals_nothing_of_another_type(heights: UnitRegistry):
    value = ScaleValue(1000, heights.parse_scale("aal"))
    height = Quantity(1000, heights.parse("ft"))
    for other in [None, 1000, 1000.0, "1000 aal", height, np.array([1000.0])]:
        assert (value == other) is False
        assert (other == value) is False
        assert (value != other) is True
        assert (other != value) is True
    assert value not in [None, 1000, height]


def test_has_no_hash_no_truth_value_and_no_ordering(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    value = ScaleValue(1500, alt)
    with pytest.raises(TypeError, match="unhashable"):
        hash(value)
    with pytest.raises(TypeError, match="no truth value"):
        bool(value)
    with pytest.raises(TypeError, match="no truth value"):
        bool(ScaleValue(0, alt))
    with pytest.raises(TypeError, match="no truth value"):
        bool(ScaleValue(np.array([0.0, 1500.0]), alt))
    with pytest.raises(TypeError, match="not supported"):
        _ = value < ScaleValue(2000, alt)  # type: ignore[operator]


def test_is_close_within_a_quantity(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    ft = heights.parse("ft")
    # 1000 aal is 554.8 alt: the two values are 0.2 m apart, between 0.5 ft and 1 ft.
    value, other = ScaleValue(1000, aal), ScaleValue(555, alt)
    assert value.is_close(other, Quantity(1, ft)) is True
    assert other.is_close(value, Quantity(1, ft)) is True
    assert value.is_close(other, Quantity(0.5, ft)) is False
    assert other.is_close(value, tolerance=Quantity(0.5, ft)) is False
    # One value written on two scales is close within a rounding error, and not within zero.
    assert value.is_close(ScaleValue(554.8, alt), Quantity(1e-9, ft)) is True


def test_is_close_elementwise_for_arrays(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    m = heights.parse("m")
    values = ScaleValue(np.array([0.0, 1000.0]), aal)
    other = ScaleValue(555, alt)
    np.testing.assert_array_equal(values.is_close(other, Quantity(1, m)), [False, True])
    np.testing.assert_array_equal(other.is_close(values, Quantity(1, m)), [False, True])
    # The values are 0.2 m apart, and the tolerance is converted: 0.5 ft are less than that.
    half_a_foot = Quantity(0.5, heights.parse("ft"))
    np.testing.assert_array_equal(values.is_close(other, half_a_foot), [False, False])
    # A tolerance for each element.
    tolerances = Quantity(np.array([400.0, 0.1]), m)
    np.testing.assert_array_equal(values.is_close(other, tolerances), [True, False])


def test_is_close_with_magnitudes_that_are_not_floats(heights: UnitRegistry):
    alt, m = heights.parse_scale("alt"), heights.parse("m")
    half, third = ScaleValue(Fraction(1, 2), alt), ScaleValue(Fraction(1, 3), alt)
    assert half.is_close(third, Quantity(Fraction(1, 6), m)) is True
    assert half.is_close(third, Quantity(Fraction(1, 7), m)) is False


def test_is_close_takes_values_on_related_scales_and_a_quantity_of_their_kind(
    heights: UnitRegistry,
):
    alt, pos = heights.parse_scale("alt"), heights.parse_scale("pos")
    m, s = heights.parse("m"), heights.parse("s")
    value = ScaleValue(1500, alt)
    with pytest.raises(UnitError, match="cannot relate scales `alt` and `pos`"):
        value.is_close(ScaleValue(1500, pos), Quantity(1, m))
    with pytest.raises(UnitError, match="cannot relate scales `alt` and `pos`"):
        ScaleValue(np.array([1500.0]), alt).is_close(ScaleValue(1500, pos), Quantity(1, m))
    with pytest.raises(UnitError, match="`time` and `length`"):
        value.is_close(value, Quantity(1, s))
    with pytest.raises(UnitError, match="`time` and `length`"):
        value.is_close(value, Quantity(np.array([1.0]), s))
    with pytest.raises(TypeError):
        value.is_close(Quantity(1500, m), Quantity(1, m))  # type: ignore[arg-type]


def test_is_close_requires_a_tolerance_and_has_no_relative_one(heights: UnitRegistry):
    value = ScaleValue(1500, heights.parse_scale("alt"))
    with pytest.raises(TypeError, match="tolerance"):
        value.is_close(value)  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        value.is_close(value, 1.0)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="rel_tol"):
        value.is_close(value, Quantity(1, heights.parse("m")), rel_tol=1e-9)  # type: ignore[call-arg]


@pytest.mark.parametrize(
    "tolerance",
    [-1.0, float("nan"), Fraction(-1, 10), np.array([0.1, -1.0]), np.array([0.1, np.nan])],
)
def test_a_negative_or_nan_tolerance_is_an_error(heights: UnitRegistry, tolerance: object):
    alt = heights.parse_scale("alt")
    for value in [ScaleValue(1500, alt), ScaleValue(np.array([0.0, 1500.0]), alt)]:
        with pytest.raises(QuantityError, match="as a tolerance"):
            value.is_close(value, Quantity(tolerance, heights.parse("m")))  # type: ignore[arg-type]


def test_an_invalid_tolerance_is_named_in_the_unit_of_the_root_scale(heights: UnitRegistry):
    aal = heights.parse_scale("aal")
    value = ScaleValue(1000, aal)
    with pytest.raises(QuantityError, match="`-0.3048 m`"):
        value.is_close(value, Quantity(-1, heights.parse("ft")))


def test_physical_cmp_orders_values_on_their_root_scale(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    # 1000 aal is 554.8 alt.
    value = ScaleValue(1000, aal)
    assert value.physical_cmp(ScaleValue(500, alt)) == 1
    assert ScaleValue(500, alt).physical_cmp(value) == -1
    assert value.physical_cmp(ScaleValue(1000, aal)) == 0
    assert value.physical_cmp(ScaleValue(float("nan"), alt)) is None
    assert value.physical_cmp(ScaleValue(1000, heights.parse_scale("pos"))) is None


def test_physical_cmp_with_magnitudes_that_are_not_floats(heights: UnitRegistry):
    alt, aal = heights.parse_scale("alt"), heights.parse_scale("aal")
    half, third = ScaleValue(Fraction(1, 2), alt), ScaleValue(Fraction(1, 3), alt)
    assert half.physical_cmp(third) == 1
    assert third.physical_cmp(half) == -1
    assert half.physical_cmp(ScaleValue(Fraction(1, 2), alt)) == 0
    assert half.physical_cmp(ScaleValue(1000, aal)) == -1
    assert half.physical_cmp(ScaleValue(Fraction(1, 2), heights.parse_scale("pos"))) is None
    assert half.physical_cmp(ScaleValue(float("nan"), alt)) is None


def test_physical_cmp_takes_single_values(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    values = ScaleValue(np.array([0.0, 1500.0]), alt)
    with pytest.raises(TypeError, match="arrays have no single order"):
        values.physical_cmp(ScaleValue(1500, alt))
    with pytest.raises(TypeError, match="arrays have no single order"):
        ScaleValue(1500, alt).physical_cmp(values)
    with pytest.raises(TypeError):
        values.physical_cmp(Quantity(1500, heights.parse("m")))  # type: ignore[arg-type]


def test_shape_follows_the_magnitude(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    table = ScaleValue(np.ones((2, 3)), alt)
    assert (table.shape, table.ndim, table.size) == ((2, 3), 2, 6)
    for scalar in [ScaleValue(1500, alt), ScaleValue(Fraction(1, 2), alt)]:
        assert (scalar.shape, scalar.ndim, scalar.size) == ((), 0, 1)


def test_indexing_and_iteration_keep_the_scale(heights: UnitRegistry):
    aal = heights.parse_scale("aal")
    values = ScaleValue(np.array([0.0, 500.0, 1000.0]), aal)
    assert len(values) == 3
    first = values[0]
    assert isinstance(first, ScaleValue)
    assert (first.magnitude, first.scale) == (0.0, aal)
    assert isinstance(first.magnitude, float)
    assert values[-1].magnitude == 1000.0
    assert values[1:].scale == aal
    np.testing.assert_array_equal(values[1:].magnitude, [500.0, 1000.0])
    np.testing.assert_array_equal(values[values.magnitude > 100].magnitude, [500.0, 1000.0])
    elements = list(values)
    assert [element.magnitude for element in elements] == [0.0, 500.0, 1000.0]
    assert all(isinstance(element, ScaleValue) and element.scale == aal for element in elements)
    table = ScaleValue(np.arange(6.0).reshape(2, 3), aal)
    assert len(table) == 2
    assert [row.shape for row in table] == [(3,), (3,)]
    assert table[1, 2].magnitude == 5.0
    with pytest.raises(IndexError):
        values[3]


@pytest.mark.parametrize("use", [len, lambda v: v[0], iter], ids=["len", "index", "iter"])
def test_a_single_value_has_no_elements(heights: UnitRegistry, use: Callable[[ScaleValue], object]):
    alt = heights.parse_scale("alt")
    for single in [ScaleValue(1500, alt), ScaleValue(Fraction(1, 2), alt)]:
        with pytest.raises(TypeError, match="scalar magnitude"):
            use(single)


def test_membership_is_an_equality_and_has_none_between_values(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    values = ScaleValue(np.array([0.0, 1500.0]), alt)
    assert 1500 not in values  # type: ignore[operator]
    with pytest.raises(TypeError, match="no `==`"):
        _ = ScaleValue(1500, alt) in values


@pytest.mark.parametrize(
    "convert",
    [np.asarray, np.array, lambda v: np.array([v, v])],
    ids=["asarray", "array", "an array of values"],
)
def test_a_value_holding_an_array_does_not_become_a_plain_array(
    heights: UnitRegistry, convert: Callable[[ScaleValue], object]
):
    values = ScaleValue(np.array([0.0, 1500.0]), heights.parse_scale("alt"))
    with pytest.raises(TypeError, match="value.magnitude"):
        convert(values)


def test_a_single_value_is_one_element_of_an_array_of_objects(heights: UnitRegistry):
    alt = heights.parse_scale("alt")
    one, other = ScaleValue(1500, alt), ScaleValue(250, alt)
    boxed = np.asarray(one)
    assert boxed.shape == () and boxed.dtype == object and boxed.item() is one
    pair = np.array([one, other])
    assert pair.shape == (2,) and pair[0] is one and pair[1] is other
    assert np.asarray(one, dtype=object).item() is one
    with pytest.raises(TypeError, match="would drop its scale"):
        np.asarray(one, dtype=float)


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
