"""Columns of quantities in pandas."""

import pickle

import pytest
from pandas.api.types import pandas_dtype

from inchworm_quantities import Quantity, UnitError, get_default_registry
from inchworm_quantities.pandas import QuantityDtype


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
