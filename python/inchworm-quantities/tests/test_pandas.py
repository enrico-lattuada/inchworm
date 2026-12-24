"""Columns of quantities in pandas."""

import pickle
from fractions import Fraction

import numpy as np
import pandas as pd
import pytest
from pandas.api.types import pandas_dtype

from inchworm_quantities import Quantity, UnitError, get_default_registry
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
