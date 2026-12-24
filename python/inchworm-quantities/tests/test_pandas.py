"""Columns of quantities in pandas."""

import operator
import pickle
from collections.abc import Callable
from fractions import Fraction
from typing import Any

import numpy as np
import pandas as pd
import pytest
from pandas.api.types import pandas_dtype

from inchworm_quantities import (
    CompatPolicy,
    CompatRule,
    Quantity,
    QuantityError,
    UnitError,
    allow,
    get_default_registry,
)
from inchworm_quantities.pandas import QuantityArray, QuantityDtype


@pytest.mark.parametrize("unit", ["m", "km/h", "kg*m^2/s^2", "m^(1/2)", "degC", "1"])
def test_pandas_finds_the_dtype_by_its_name(unit: str):
    dtype = QuantityDtype(unit)
    assert dtype.unit == get_default_registry().parse(unit)
    assert str(dtype) == dtype.name == f"inchworm[{dtype.unit}]"
    assert pandas_dtype(dtype.name) == dtype


def test_a_dtype_takes_a_unit_or_its_text():
    metre = get_default_registry().parse("m")
    assert QuantityDtype(metre) == QuantityDtype("m")
    assert repr(QuantityDtype(metre)) == "QuantityDtype('m')"
    assert QuantityDtype("m").type is Quantity


@pytest.mark.parametrize(
    ("other", "equal"),
    [
        (QuantityDtype("m"), True),
        ("inchworm[m]", True),
        (QuantityDtype("km"), False),
        ("category", False),
    ],
)
def test_dtypes_are_equal_when_their_units_are(other: object, equal: bool):
    assert (QuantityDtype("m") == other) is equal


def test_equal_dtypes_have_the_same_hash():
    assert hash(QuantityDtype("m")) == hash(QuantityDtype("m"))


def test_an_unknown_unit_is_reported_as_such():
    with pytest.raises(UnitError, match="foo"):
        pandas_dtype("inchworm[foo]")


@pytest.mark.parametrize("name", ["inchworm", "inchworm[m] ", "other[m]"])
def test_other_names_are_left_to_pandas(name: str):
    with pytest.raises(TypeError, match="not understood"):
        pandas_dtype(name)


def test_the_unit_of_a_dtype_is_read_only():
    with pytest.raises(AttributeError):
        QuantityDtype("m").unit = get_default_registry().parse("km")  # type: ignore[misc]


def test_a_dtype_pickles():
    dtype = QuantityDtype("km/h")
    assert pickle.loads(pickle.dumps(dtype)) == dtype


def lengths(*magnitudes: float) -> QuantityArray:
    return QuantityArray(Quantity(np.array(magnitudes), "m"))


def magnitudes(array: QuantityArray) -> list[float]:
    return [float(magnitude) for magnitude in array.quantity.magnitude]


def test_a_column_converts_quantities_to_the_unit_of_its_dtype():
    column = pd.Series([Quantity(1, "km"), Quantity(500, "m")], dtype="inchworm[m]")
    assert column.dtype == QuantityDtype("m")
    assert magnitudes(column.array) == [1000, 500]
    whole = pd.Series(Quantity(np.array([1.0, 2.0]), "km"), dtype="inchworm[m]")
    assert magnitudes(whole.array) == [1000, 2000]


@pytest.mark.parametrize(
    "numbers", [np.array([1, 2]), np.array([1.0, 2.0]), [1, 2.0], [np.int64(1), Fraction(2)]]
)
def test_a_column_takes_numbers_in_the_unit_of_its_dtype(numbers: object):
    column = pd.Series(numbers, dtype="inchworm[km]")
    assert column.array.quantity.unit == QuantityDtype("km").unit
    assert magnitudes(column.array) == [1, 2]


def test_without_a_dtype_the_first_quantity_gives_the_unit():
    array = QuantityArray._from_sequence([None, Quantity(1, "km"), Quantity(500, "m")])
    assert array.dtype == QuantityDtype("km")
    assert magnitudes(array)[1:] == [1, 0.5]
    with pytest.raises(TypeError, match="give a dtype"):
        QuantityArray._from_sequence([None])
    with pytest.raises(TypeError, match="give it a unit"):
        QuantityArray._from_sequence([Quantity(1, "km"), 2.0])


@pytest.mark.parametrize("missing", [None, np.nan, np.float32("nan"), pd.NA, Quantity(np.nan, "m")])
def test_a_missing_value_reads_as_nan(missing: object):
    column = pd.Series([Quantity(1, "m"), missing], dtype="inchworm[m]")
    assert column.isna().tolist() == [False, True]
    assert column.count() == 1
    for element in [column[1], list(column)[1], np.asarray(column)[1]]:
        assert isinstance(element, float) and np.isnan(element)


def test_a_column_refuses_what_it_cannot_hold():
    with pytest.raises(TypeError, match="'a'"):
        pd.Series(["a"], dtype="inchworm[m]")
    with pytest.raises(UnitError):
        pd.Series([Quantity(1, "s")], dtype="inchworm[m]")
    with pytest.raises(ValueError, match="one axis"):
        QuantityArray(Quantity(1, "m"))


@pytest.mark.parametrize("dtype", ["complex", "timedelta64[s]"])
def test_a_column_refuses_magnitudes_that_are_not_real(dtype: str):
    with pytest.raises(TypeError, match="real magnitudes"):
        QuantityArray(Quantity(np.array([1, 2], dtype=dtype), "m"))


def test_an_element_is_a_quantity_and_a_selection_is_a_column():
    column = pd.Series(lengths(1, 2, 3))
    assert column[0] == Quantity(1, "m")
    assert list(column) == [Quantity(1, "m"), Quantity(2, "m"), Quantity(3, "m")]
    for selection in [column[1:].array, column[column.index > 0].array, column.array[[1, 2]]]:
        assert isinstance(selection, QuantityArray)
        assert magnitudes(selection) == [2, 3]


def test_an_array_shares_its_magnitudes_unless_copied():
    values = np.array([1.0, 2.0])
    array = QuantityArray(Quantity(values, "m"))
    assert np.shares_memory(array.quantity.magnitude, values)
    assert np.shares_memory(array[1:].quantity.magnitude, values)
    assert not np.shares_memory(array.copy().quantity.magnitude, values)


def test_a_column_becomes_an_array_of_quantities_not_of_numbers():
    column = pd.Series(lengths(1, 2))
    assert list(np.asarray(column)) == [Quantity(1, "m"), Quantity(2, "m")]
    with pytest.raises(TypeError, match="would drop its unit"):
        np.asarray(column, dtype=float)
    with pytest.raises(ValueError, match="copying"):
        np.asarray(column.array, copy=False)


def test_a_column_shows_its_unit():
    lines = repr(pd.Series(lengths(1, np.nan))).splitlines()
    assert [line.split() for line in lines] == [
        ["0", "1", "m"],
        ["1", "NaN"],
        ["dtype:", "inchworm[m]"],
    ]


@pytest.mark.parametrize(
    ("key", "value", "expected"),
    [
        (0, Quantity(1, "km"), [1000, 2, 3]),
        (0, Quantity(5, "m"), [5, 2, 3]),
        (0, None, [np.nan, 2, 3]),
        (0, np.nan, [np.nan, 2, 3]),
        (slice(0, 2), Quantity(1, "km"), [1000, 1000, 3]),
        (slice(0, 2), Quantity(np.array([1.0, 2.0]), "km"), [1000, 2000, 3]),
        (slice(0, 2), [Quantity(1, "km"), None], [1000, np.nan, 3]),
        (slice(0, 2), pd.Series([1, 2], dtype="inchworm[km]"), [1000, 2000, 3]),
        ([True, False, True], Quantity(0, "m"), [0, 2, 0]),
    ],
)
def test_assigned_quantities_take_the_unit_of_the_column(
    key: int | slice | list[int], value: object, expected: list[float]
):
    array = lengths(1, 2, 3)
    array[key] = value
    np.testing.assert_array_equal(magnitudes(array), expected)


@pytest.mark.parametrize(
    ("value", "error", "message"),
    [
        (7.0, TypeError, "not 7.0"),
        ([7.0], TypeError, "not 7.0"),
        ("abc", TypeError, "not 'abc'"),
        (Quantity(1, "s"), UnitError, "time"),
    ],
)
def test_assigning_anything_else_is_refused(value: object, error: type[Exception], message: str):
    array = lengths(1, 2)
    with pytest.raises(error, match=message):
        array[:1] = value
    assert magnitudes(array) == [1, 2]


def test_gaps_are_filled_with_quantities():
    array = lengths(1, np.nan)
    assert magnitudes(array.fillna(Quantity(1, "km"))) == [1, 1000]
    with pytest.raises(TypeError, match="give it a unit"):
        array.fillna(0.0)


def test_positions_without_a_row_are_missing():
    array = lengths(1, 2)
    np.testing.assert_array_equal(magnitudes(array.take([1, -1])), [2, 2])
    np.testing.assert_array_equal(magnitudes(array.take([1, -1], allow_fill=True)), [2, np.nan])
    filled = array.take([1, -1], allow_fill=True, fill_value=Quantity(1, "km"))
    assert magnitudes(filled) == [2, 1000]


def test_columns_of_one_kind_combine_in_the_unit_of_the_first():
    kilometres = pd.Series([1], dtype="inchworm[km]")
    joined = pd.concat([kilometres, pd.Series(lengths(500))])
    assert joined.dtype == QuantityDtype("km")
    assert list(joined) == [Quantity(1, "km"), Quantity(0.5, "km")]


@pytest.mark.parametrize("other", ["inchworm[s]", "float64"])
def test_other_columns_combine_as_objects(other: str):
    second = pd.Series([2.0], dtype=other)
    joined = pd.concat([pd.Series(lengths(1)), second])
    assert joined.dtype == object
    assert list(joined) == [Quantity(1, "m"), second[0]]


def test_partially_compatible_columns_combine_if_allowed():
    columns = [pd.Series([1.0], dtype=f"inchworm[{unit}]") for unit in ("Hz", "Bq")]
    assert pd.concat(columns).dtype == object
    with allow(CompatRule.all_partial()):
        assert pd.concat(columns).dtype == QuantityDtype("Hz")


def test_a_column_does_not_mix_readings_and_differences():
    reading, difference = Quantity(20, "degC"), Quantity(3, "delta_degC")
    readings = QuantityArray._from_sequence([reading, None])
    with pytest.raises(QuantityError):
        readings[0] = difference
    with pytest.raises(QuantityError):
        readings.fillna(difference)
    with pytest.raises(QuantityError):
        QuantityArray._from_sequence([reading, difference])
    columns = [pd.Series(QuantityArray._from_sequence([q])) for q in (reading, difference)]
    assert list(pd.concat(columns)) == [reading, difference]
    # A dtype asks for the conversion, as `to` does.
    kelvins = pd.Series([Quantity(300, "K")], dtype="inchworm[degC]")
    assert kelvins[0] == Quantity(300, "K").to("degC")


def test_a_column_converts_to_other_dtypes():
    column = pd.Series(lengths(500, np.nan))
    kilometres = column.astype(QuantityDtype("km"))
    assert kilometres.dtype == QuantityDtype("km") and kilometres[0] == Quantity(0.5, "km")
    assert column.astype(object)[0] == Quantity(500, "m")
    assert column.astype(str)[0] == "500 m"
    with pytest.raises(UnitError):
        column.astype(QuantityDtype("s"))
    with pytest.raises(TypeError, match="would drop its unit"):
        column.astype(float)


def test_an_array_of_read_only_magnitudes_is_read_only():
    values = np.array([1.0, 2.0])
    values.flags.writeable = False
    array = QuantityArray(Quantity(values, "m"))
    for shared in [array, array[:1]]:
        with pytest.raises(ValueError, match="read-only"):
            shared[0] = Quantity(5, "m")
    copied = array.copy()
    copied[0] = Quantity(5, "m")
    assert magnitudes(copied) == [5, 2]


def test_a_read_only_array_shares_read_only_magnitudes():
    values = np.array([1.0, 2.0])
    array = QuantityArray(Quantity(values, "m"))
    assert array.quantity.magnitude.flags.writeable
    array._readonly = True
    assert not array.quantity.magnitude.flags.writeable
    for shared in [array, array[:1]]:
        with pytest.raises(ValueError, match="read-only"):
            shared[0] = Quantity(5, "m")
    # Only this array is read-only, not the values it was made of.
    assert values.flags.writeable


def test_results_that_can_join_a_column_stay_in_it():
    column = pd.Series(lengths(1000, np.nan))
    mapped = column.map(lambda q: Quantity(1, "km") + q, na_action="ignore")
    assert mapped.dtype == QuantityDtype("m")
    np.testing.assert_array_equal(magnitudes(mapped.array), [2000, np.nan])


def test_other_results_leave_the_column():
    numbers = pd.Series(lengths(1, 2)).map(lambda q: q.magnitude)
    assert numbers.dtype == float and list(numbers) == [1, 2]
    readings = pd.Series(QuantityArray(Quantity(np.array([20.0]), "degC")))
    differences = readings.map(lambda q: q - Quantity(17, "degC"))
    assert differences.dtype == object
    assert differences[0].is_close(Quantity(3, "K"))


def test_a_new_row_takes_the_unit_of_the_column():
    column = pd.Series(lengths(1))
    column.loc["new"] = Quantity(1, "km")
    assert magnitudes(column.array) == [1, 1000]


def test_inserted_and_shifted_values_take_the_unit_of_the_column():
    array = lengths(1, 2)
    assert magnitudes(array.insert(1, Quantity(1, "km"))) == [1, 1000, 2]
    np.testing.assert_array_equal(magnitudes(array.insert(0, None)), [np.nan, 1, 2])
    assert magnitudes(array.shift(1, Quantity(1, "km"))) == [1000, 1]
    np.testing.assert_array_equal(magnitudes(array.shift()), [np.nan, 1])


@pytest.mark.parametrize("value", [7.0, Quantity(3, "delta_degC")])
def test_values_that_cannot_join_are_not_inserted(value: object):
    readings = QuantityArray(Quantity(np.array([20.0]), "degC"))
    with pytest.raises((TypeError, QuantityError)):
        readings.insert(0, value)
    with pytest.raises((TypeError, QuantityError)):
        readings.shift(1, value)


def series(*magnitudes: float, unit: str = "m") -> Any:
    """A Series of quantities. `Any`, since the stubs of pandas do not know that its operators take
    quantities."""
    return pd.Series(QuantityArray(Quantity(np.array(magnitudes, dtype=float), unit)))


@pytest.mark.parametrize(
    ("operation", "other", "unit", "expected"),
    [
        (operator.add, series(1000, 2000), "m", [1001, 2002]),
        (operator.add, Quantity(1, "km"), "m", [1001, 1002]),
        (operator.sub, Quantity(1, "km"), "m", [-999, -998]),
        (operator.mul, Quantity(3, "N"), "m*N", [3, 6]),
        (operator.mul, get_default_registry().parse("s"), "m*s", [1, 2]),
        (operator.mul, 2, "m", [2, 4]),
        (operator.mul, np.array([3.0, 4.0]), "m", [3, 8]),
        (operator.mul, pd.Series([3, None], dtype="Int64"), "m", [3, np.nan]),
        (operator.truediv, Quantity(2, "s"), "m/s", [0.5, 1]),
        (operator.truediv, series(1, 4), "1", [1, 0.5]),
    ],
)
def test_a_column_computes_with_units(
    operation: Callable[..., Any], other: object, unit: str, expected: list[float]
):
    result = operation(series(1, 2), other)
    assert result.dtype == QuantityDtype(unit)
    np.testing.assert_array_equal(magnitudes(result.array), expected)


@pytest.mark.parametrize(
    ("operation", "other", "unit", "expected"),
    [
        (operator.add, Quantity(1, "km"), "km", [1.001, 1.002]),
        (operator.sub, Quantity(3, "m"), "m", [2, 1]),
        (operator.mul, 2, "m", [2, 4]),
        (operator.mul, np.array([3.0, 4.0]), "m", [3, 8]),
        (operator.truediv, Quantity(2, "m^2"), "m", [2, 1]),
        (operator.truediv, np.array([3.0, 4.0]), "1/m", [3, 2]),
    ],
)
def test_a_column_can_be_on_the_right(
    operation: Callable[..., Any], other: object, unit: str, expected: list[float]
):
    result = operation(other, series(1, 2))
    assert result.dtype == QuantityDtype(unit)
    np.testing.assert_allclose(magnitudes(result.array), expected)
    np.testing.assert_allclose(magnitudes(operation(other, lengths(1, 2))), expected)


def test_powers_of_columns():
    areas = series(4, 9, unit="m^2")
    power: Any = np.power  # Its stubs do not know that it takes quantities.
    for sides in (areas ** Fraction(1, 2), power(areas, Fraction(1, 2))):
        assert sides.dtype == QuantityDtype("m") and magnitudes(sides.array) == [2, 3]
    decay = 0.5 ** (series(1, 2, unit="h") / Quantity(60, "min"))
    assert decay.dtype == QuantityDtype("1") and magnitudes(decay.array) == [0.5, 0.25]
    with pytest.raises(ValueError, match="exact scalar exponent"):
        areas**0.5


@pytest.mark.parametrize(
    ("comparison", "mirrored", "expected"),
    [
        (operator.eq, operator.eq, [False, True, False, False]),
        (operator.ne, operator.ne, [True, False, True, True]),
        (operator.lt, operator.gt, [True, False, False, False]),
        (operator.le, operator.ge, [True, True, False, False]),
        (operator.gt, operator.lt, [False, False, True, False]),
        (operator.ge, operator.le, [False, True, True, False]),
    ],
)
def test_columns_compare_in_physical_terms(
    comparison: Callable[..., Any], mirrored: Callable[..., Any], expected: list[bool]
):
    column = series(999, 1000, 1001, np.nan)
    kilometre = Quantity(1, "km")
    others = [kilometre, series(1, 1, 1, 1, unit="km"), lengths(1000, 1000, 1000, 1000)]
    for other in others:
        assert list(comparison(column, other)) == expected
    assert list(mirrored(kilometre, column)) == expected


def test_readings_compare_across_units():
    readings = series(20, 30, unit="degC")
    assert list(readings < Quantity(80, "degF")) == [True, False]
    difference = Quantity(300, "K")
    assert list(readings == difference) == [False, False]
    with pytest.raises(QuantityError, match="a reading and a difference"):
        _ = readings < difference


def test_ratios_compare_with_numbers():
    ratios = series(50, 150, unit="%")
    assert list(ratios < 1) == [True, False]
    assert list(ratios == np.array([0.5, 1.0])) == [True, False]


@pytest.mark.parametrize(
    ("other", "error", "message"),
    [
        (Quantity(1, "s"), UnitError, "cannot convert"),
        (1.0, UnitError, "cannot convert"),
        ("a", TypeError, "does not compare with 'a'"),
        (pd.Series(["a", "b"]), TypeError, "dtype"),
    ],
)
def test_what_does_not_compare_is_unequal_and_has_no_order(
    other: object, error: type[Exception], message: str
):
    column = series(1, 2)
    assert list(column == other) == [False, False]
    assert list(column != other) == [True, True]
    with pytest.raises(error, match=message):
        _ = column < other


@pytest.mark.parametrize("missing", [None, np.nan, pd.NA])
def test_nothing_is_equal_to_a_missing_value(missing: object):
    column = series(1, np.nan)
    assert list(column == missing) == list(column < missing) == [False, False]
    assert list(column != missing) == [True, True]


def test_quantities_without_a_common_unit_are_not_silently_unequal():
    kilometres = [Quantity(1, "km"), Quantity(2, "km")]
    for comparison in (operator.eq, operator.ne):
        with pytest.raises(TypeError, match="dtype object"):
            comparison(series(1000, 2000), pd.Series(kilometres))
        with pytest.raises(TypeError, match="does not compare"):
            comparison(lengths(1000, 2000), kilometres)


def test_only_columns_of_one_length_compare():
    for comparison in (operator.eq, operator.lt):
        with pytest.raises(ValueError, match="3 and 1 rows"):
            comparison(lengths(1, 2, 3), lengths(1))


def test_comparisons_select_rows():
    column = series(500, 2000, np.nan)
    assert magnitudes(column[column > Quantity(1, "km")].array) == [2000]
    assert list(column.between(Quantity(0, "km"), Quantity(1, "km"))) == [True, False, False]
    assert Quantity(2, "km") in column.array
    assert Quantity(2, "s") not in column.array


def test_columns_are_aligned_by_their_labels():
    left, right = series(1, 2), series(10, 20)
    left.index, right.index = ["a", "b"], ["b", "c"]
    np.testing.assert_array_equal(magnitudes((left + right).array), [np.nan, 12, np.nan])


@pytest.mark.parametrize("missing", [None, np.nan, pd.NA])
def test_a_missing_operand_gives_missing_results(missing: Any):
    column = series(1, 2)
    for result in (column + missing, missing - column, column * missing, missing * column):
        assert result.dtype == QuantityDtype("m") and result.isna().all()


def test_columns_of_readings_subtract_to_differences():
    readings = series(20, 30, unit="degC")
    assert (readings - readings).dtype == QuantityDtype("K")
    assert magnitudes((readings - Quantity(20, "degC")).array) == [0, 10]
    with pytest.raises(QuantityError, match="two readings"):
        readings + readings


@pytest.mark.parametrize(
    ("other", "error", "message"),
    [
        (2.0, TypeError, "unsupported operand"),
        (Quantity(1, "s"), UnitError, "cannot convert"),
        (pd.Series([Quantity(1, "m"), Quantity(2, "m")]), TypeError, "dtype object"),
        (np.array([1, 2], dtype="timedelta64[s]"), TypeError, "dtype timedelta64"),
        (pd.Series(["a", "b"], dtype="category"), TypeError, "dtype category"),
    ],
)
def test_a_column_adds_only_quantities_of_its_kind(
    other: object, error: type[Exception], message: str
):
    with pytest.raises(error, match=message):
        series(1, 2) + other


@pytest.mark.parametrize("other", [np.array([3.0]), lengths(3), Quantity(np.array([3.0]), "m")])
def test_a_single_row_is_not_repeated(other: Any):
    with pytest.raises(ValueError, match="rows"):
        lengths(1, 2) * other
    with pytest.raises(ValueError, match="rows"):
        other * lengths(1, 2)


def test_results_do_not_share_the_magnitudes_of_the_column():
    array = lengths(1, 2)
    for result in (array * get_default_registry().parse("s"), +array):
        result[0] = Quantity(9, result.dtype.unit)
    assert magnitudes(array) == [1, 2]


def test_a_column_changes_sign():
    signed = series(-1, 2)
    assert magnitudes((-signed).array) == [1, -2]
    assert magnitudes((+signed).array) == [-1, 2]
    assert magnitudes(abs(signed).array) == magnitudes(abs(signed.array)) == [1, 2]


def test_numpy_functions_take_columns():
    areas = series(4, 9, unit="m^2")
    sides = np.sqrt(areas)
    assert sides.dtype == QuantityDtype("m") and magnitudes(sides.array) == [2, 3]
    ratios = np.log10(areas / Quantity(4, "m^2"))
    assert ratios.dtype == float and ratios[0] == 0
    divide: Any = np.divmod  # Its stubs do not know that it takes quantities.
    quotients, remainders = divide(areas.array, Quantity(5, "m^2"))
    assert list(quotients) == [0, 1] and magnitudes(remainders) == [4, 4]
    assert isinstance(np.hypot(areas.array, areas), pd.Series)
    with pytest.raises(UnitError):
        np.exp(areas)


def test_numpy_reductions_give_an_element():
    add: Any = np.add  # Its stubs do not know that it takes quantities.
    assert add.reduce(series(4, 9).array) == Quantity(13.0, "m")
    assert isinstance(add.reduce(series(4, np.nan).array), float)


@pytest.mark.parametrize("values", [series(1, 2).array, np.ones(2)])
def test_numpy_functions_do_not_write_to_columns(values: Any):
    with pytest.raises(TypeError):
        np.add(values, values, out=series(0, 0).array)


def test_the_different_quantities_of_a_column():
    column = series(2, np.nan, 1, 2, np.nan)
    assert magnitudes(column.unique()) == pytest.approx([2, np.nan, 1], nan_ok=True)
    assert column.nunique() == 2
    assert column.duplicated().tolist() == [False, False, False, True, True]
    assert column.duplicated(keep="last").tolist() == [True, True, False, False, False]
    assert column.drop_duplicates(keep=False).tolist() == [Quantity(1, "m")]


def test_the_different_quantities_do_not_share_the_magnitudes_of_the_column():
    column = series(1, 2)
    different = column.unique()
    different[0] = Quantity(5, "m")
    assert column.tolist() == [Quantity(1, "m"), Quantity(2, "m")]


def test_quantities_are_counted():
    column = series(2, np.nan, 1, 2)
    counts = column.value_counts()
    assert counts.index.dtype == QuantityDtype("m")
    assert dict(zip(counts.index.array.quantity.magnitude, counts, strict=True)) == {2: 2, 1: 1}
    assert column.value_counts(dropna=False).tolist() == [2, 1, 1]
    assert column.mode().tolist() == [Quantity(2, "m")]
    assert series(np.nan, np.nan, 1).mode(dropna=False).isna().tolist() == [True]


def test_a_column_is_sorted_with_missing_values_last():
    column = series(2, np.nan, 10, 1)
    assert column.sort_values().index.tolist() == [3, 0, 2, 1]
    assert column.sort_values(ascending=False).index.tolist() == [2, 0, 3, 1]
    assert column.rank().tolist() == pytest.approx([2, np.nan, 3, 1], nan_ok=True)
    assert (column.idxmin(), column.idxmax()) == (3, 2)
    assert series(2, 10).is_monotonic_increasing


@pytest.mark.parametrize(
    ("value", "position"),
    [
        (Quantity(2, "m"), 1),
        (Quantity(0.002, "km"), 1),
        (Quantity(np.array([0.0, 0.01]), "km"), [0, 3]),
        ([Quantity(3, "m"), None], [2, 3]),
        (series(1, 2, unit="km"), [3, 3]),
    ],
)
def test_the_position_of_a_quantity_in_a_sorted_column(value: Any, position: int | list[int]):
    assert np.array_equal(series(1, 2, 3).searchsorted(value), position)


def test_the_position_takes_the_side_and_the_order_of_the_rows():
    assert series(1, 2, 2).searchsorted(Quantity(2, "m"), side="right") == 3
    assert series(3, 1, 2).searchsorted(Quantity(2, "m"), sorter=np.array([1, 2, 0])) == 1


@pytest.mark.parametrize(("value", "error"), [(2.0, TypeError), (Quantity(2, "s"), UnitError)])
def test_only_quantities_of_its_kind_have_a_position(value: object, error: type[Exception]):
    with pytest.raises(error):
        series(1, 2, 3).searchsorted(value)


@pytest.mark.parametrize(
    ("unit", "value"),
    [
        ("m", Quantity(1, "m")),
        ("m", Quantity(0.001, "km")),
        ("m", Quantity(1, "s")),
        ("m", 1),
        ("m", "a"),
        ("1", 1),
        ("%", 0.01),
        ("degC", Quantity(274.15, "K")),
        ("degC", Quantity(1, "delta_degC")),
    ],
)
def test_membership_agrees_with_equality(unit: str, value: object):
    column = series(1, 2, unit=unit)
    assert column.isin([value]).tolist() == (column == value).tolist()


def test_membership_in_several_values():
    column = series(1, 2, np.nan)
    assert column.isin([]).tolist() == [False, False, False]
    assert column.isin([Quantity(2, "m"), "a", 1]).tolist() == [False, True, False]
    assert column.isin([Quantity(1, "m"), None]).tolist() == [True, False, True]
    assert column.isin(series(0.001, 5, unit="km")).tolist() == [True, False, False]


def test_rows_are_grouped_by_quantities():
    lengths = pd.DataFrame({"length": series(2, 1, np.nan, 2), "count": [1, 2, 3, 4]})
    totals = lengths.groupby("length")["count"].sum()
    assert totals.tolist() == [2, 5]
    assert totals.index.tolist() == [Quantity(1, "m"), Quantity(2, "m")]


def test_tables_are_joined_by_quantities():
    left = pd.DataFrame({"length": series(3, 1, 2), "left": [1, 2, 3]})
    right = pd.DataFrame({"length": series(2, 3), "right": [4, 5]})
    joined = left.merge(right, on="length")
    assert joined["length"].dtype == QuantityDtype("m")
    assert joined[["left", "right"]].to_numpy().tolist() == [[1, 5], [3, 4]]


@pytest.mark.parametrize(
    ("method", "expected"),
    [
        ("min", Quantity(1, "m")),
        ("max", Quantity(5, "m")),
        ("sum", Quantity(9, "m")),
        ("mean", Quantity(3, "m")),
        ("median", Quantity(3, "m")),
        ("std", Quantity(2, "m")),
        ("var", Quantity(4, "m^2")),
        ("sem", Quantity(2 / 3**0.5, "m")),
    ],
)
def test_a_column_reduces_to_a_quantity(method: str, expected: Quantity):
    assert getattr(series(1, 3, np.nan, 5), method)().is_close(expected)


def test_reductions_take_the_options_of_pandas():
    column = series(1, 3, np.nan, 5)
    assert np.isnan(column.sum(skipna=False))
    assert np.isnan(column.sum(min_count=4))
    assert column.var(ddof=0).is_close(Quantity(8 / 3, "m^2"))


def test_an_empty_column_has_a_sum_but_no_mean():
    assert series().sum() == Quantity(0, "m")
    assert np.isnan(series().mean())


def test_readings_have_a_mean_but_no_sum():
    readings = series(20, 30, unit="degC")
    assert readings.mean() == Quantity(25, "degC")
    assert readings.median() == Quantity(25, "degC")
    assert readings.cummax().dtype == readings.dtype
    assert readings.std(ddof=0) == Quantity(5, "K")
    for method in ["sum", "cumsum"]:
        with pytest.raises(QuantityError):
            getattr(readings, method)()


@pytest.mark.parametrize("method", ["prod", "cumprod", "skew", "any"])
def test_reductions_without_a_rule_for_the_unit_are_refused(method: str):
    with pytest.raises((TypeError, NotImplementedError), match=method):
        getattr(series(1, 2), method)()


@pytest.mark.parametrize(
    ("method", "expected"),
    [("cumsum", [2, 3, np.nan, 6]), ("cummin", [2, 1, np.nan, 1]), ("cummax", [2, 2, np.nan, 3])],
)
def test_running_results_stay_in_the_column(method: str, expected: list[float]):
    result = getattr(series(2, 1, np.nan, 3), method)()
    assert result.dtype == QuantityDtype("m")
    assert magnitudes(result.array) == pytest.approx(expected, nan_ok=True)
    assert np.isnan(magnitudes(getattr(series(np.nan, 1), method)(skipna=False).array)).all()


def test_quantiles_of_a_column():
    column = series(1, 2, np.nan, 4)
    assert column.quantile(0.5) == Quantity(2, "m")
    quartiles = column.quantile([0.25, 0.75], interpolation="lower")
    assert quartiles.tolist() == [Quantity(1, "m"), Quantity(2, "m")]
    assert series(20, 30, unit="degC").quantile(0.5) == Quantity(25, "degC")


def test_a_table_reduces_each_column_in_its_unit():
    table = pd.DataFrame({"length": series(1, 3), "time": series(2, 4, unit="s"), "count": [1, 2]})
    assert table.mean().tolist() == [Quantity(2, "m"), Quantity(3, "s"), 1.5]
    assert table[["length"]].var().dtype == QuantityDtype("m^2")


def grouped(*magnitudes: float, unit: str = "m") -> Any:
    """The quantities in two groups, `a` for the first three and `b` for the others."""
    keys = ["a", "a", "a", "b", "b", "b"]
    return pd.DataFrame({"key": keys, "value": series(*magnitudes, unit=unit)}).groupby("key")[
        "value"
    ]


@pytest.mark.parametrize(
    ("method", "expected", "unit"),
    [
        ("sum", [9, 4], "m"),
        ("mean", [3, 2], "m"),
        ("median", [3, 2], "m"),
        ("min", [1, 1], "m"),
        ("max", [5, 3], "m"),
        ("std", [2, 2**0.5], "m"),
        ("var", [4, 2], "m^2"),
        ("sem", [2 / 3**0.5, 1], "m"),
        ("quantile", [3, 2], "m"),
        ("first", [5, 1], "m"),
    ],
)
def test_each_group_reduces_to_a_quantity(method: str, expected: list[float], unit: str):
    result = getattr(grouped(5, 1, 3, np.nan, 1, 3), method)()
    assert result.index.tolist() == ["a", "b"]
    assert result.dtype == QuantityDtype(unit)
    assert magnitudes(result.array) == pytest.approx(expected)


@pytest.mark.parametrize(
    ("method", "expected"),
    [
        ("cumsum", [5, 6, 9, np.nan, 1, 4]),
        ("cummin", [5, 1, 1, np.nan, 1, 1]),
        ("cummax", [5, 5, 5, np.nan, 1, 3]),
    ],
)
def test_running_results_start_again_in_each_group(method: str, expected: list[float]):
    result = getattr(grouped(5, 1, 3, np.nan, 1, 3), method)()
    assert result.dtype == QuantityDtype("m")
    assert magnitudes(result.array) == pytest.approx(expected, nan_ok=True)


def test_ranks_and_positions_in_a_group_are_numbers():
    ranks = grouped(5, 1, 3, np.nan, 1, 3).rank()
    assert ranks.dtype == float
    assert ranks.tolist() == pytest.approx([3, 1, 2, np.nan, 1, 2], nan_ok=True)
    assert grouped(5, 1, 3, np.nan, 1, 3).idxmax().tolist() == [0, 5]


def test_a_group_without_values_has_a_missing_result():
    empty = grouped(5, 1, 3, np.nan, np.nan, np.nan)
    for method in ["mean", "std", "quantile"]:
        assert getattr(empty, method)().isna().tolist() == [False, True]


def test_groups_of_readings_have_a_mean_but_no_sum():
    readings = grouped(20, 30, 40, 10, 10, 10, unit="degC")
    assert readings.mean().tolist() == [Quantity(30, "degC"), Quantity(10, "degC")]
    assert readings.std().tolist() == [Quantity(10, "K"), Quantity(0, "K")]
    assert readings.cummin().dtype == QuantityDtype("degC")
    with pytest.raises(QuantityError):
        readings.sum()


@pytest.mark.parametrize("method", ["prod", "cumprod", "any"])
def test_groups_have_no_result_without_a_rule_for_the_unit(method: str):
    with pytest.raises(TypeError, match=method):
        getattr(grouped(1, 2, 3, 4, 5, 6), method)()


def labelled(*magnitudes: float, unit: str = "m") -> Any:
    """A Series of quantities with an index and a name."""
    values = QuantityArray(Quantity(np.array(magnitudes), unit))
    return pd.Series(values, index=pd.Index(["a", "b"], name="row"), name="length")


def test_the_accessor_gives_the_unit_and_the_magnitudes():
    column = labelled(1, np.nan)
    assert column.inchworm.unit == get_default_registry().parse("m")
    expected = pd.Series([1, np.nan], index=column.index, name="length")
    pd.testing.assert_series_equal(column.inchworm.magnitude, expected)


def test_the_accessor_converts_a_column():
    column = labelled(1500, np.nan)
    expected = labelled(1.5, np.nan, unit="km")
    pd.testing.assert_series_equal(column.inchworm.to("km"), expected)
    pd.testing.assert_series_equal(column.inchworm.to(expected.dtype.unit), expected)
    with pytest.raises(UnitError):
        column.inchworm.to("s")


def test_the_accessor_takes_a_policy():
    column = labelled(1, 2, unit="Hz")
    with pytest.raises(UnitError):
        column.inchworm.to("Bq")
    converted = column.inchworm.to("Bq", policy=CompatPolicy(CompatRule.all_partial()))
    assert converted.dtype == QuantityDtype("Bq")


def test_the_results_of_the_accessor_do_not_change_the_column():
    column = labelled(1, 2)
    for result in (column.inchworm.magnitude, column.inchworm.to("m")):
        result.iloc[0] = result.iloc[1]
    assert column.tolist() == [Quantity(1, "m"), Quantity(2, "m")]


def test_only_columns_of_quantities_have_the_accessor():
    numbers: Any = pd.Series([1.0, 2.0])
    assert not hasattr(numbers, "inchworm")
    with pytest.raises(AttributeError, match="float64"):
        _ = numbers.inchworm
