"""pandas' own tests for extension arrays, run on columns of quantities."""

import operator
from collections.abc import Callable

import numpy as np
import pandas as pd
import pytest

# Fixtures that the tests of pandas ask for by name.
from pandas.conftest import (  # noqa: F401
    all_arithmetic_operators,
    all_boolean_reductions,
    all_numeric_accumulations,
    all_numeric_reductions,
    all_reductions,
    using_nan_is_na,
)
from pandas.tests.extension import base
from pandas.tests.extension.conftest import (  # noqa: F401
    all_data,
    as_array,
    as_frame,
    as_series,
    box_in_series,
    data_repeated,
    fillna_method,
    groupby_apply_op,
    invalid_scalar,
    use_numpy,
)

from inchworm_quantities import Quantity, UnitError
from inchworm_quantities.pandas import QuantityArray, QuantityDtype

# Tests of pandas that use what single quantities do not have. One that starts to pass fails the run,
# as a reminder to remove it from here.
UNSUPPORTED = {
    "test_merge_on_extension_array": "a hash, to look up keys that are in order",
    "test_sort_values_frame": "a hash, to sort by more than one column",
    "test_groupby_extension_transform": "a hash, to name a group",
    "test_groupby_extension_apply": "a hash, to name a group",
    "test_combine_le": "an order",
    "test_json_roundtrip": "a form in JSON",
}


@pytest.fixture(autouse=True)
def expect_failure(request: pytest.FixtureRequest):
    if feature := UNSUPPORTED.get(request.node.originalname):
        request.node.add_marker(pytest.mark.xfail(reason=f"needs {feature}", strict=True))


def metres(*magnitudes: float) -> QuantityArray:
    return QuantityArray(Quantity(np.array(magnitudes), "m"))


@pytest.fixture
def dtype() -> QuantityDtype:
    return QuantityDtype("m")


@pytest.fixture
def data() -> QuantityArray:
    """Ten elements, none missing, the first two different."""
    return metres(1, 2, 3, 4, 5, 6, 7, 8, 9, 10)


@pytest.fixture
def data_missing() -> QuantityArray:
    """A missing element, then a valid one."""
    return metres(np.nan, 1)


@pytest.fixture
def data_for_sorting() -> QuantityArray:
    """`[B, C, A]`, where `A < B < C`."""
    return metres(2, 3, 1)


@pytest.fixture
def data_missing_for_sorting() -> QuantityArray:
    """`[B, missing, A]`, where `A < B`."""
    return metres(2, np.nan, 1)


@pytest.fixture
def data_for_grouping() -> QuantityArray:
    """`[B, B, missing, missing, A, A, B, C]`, where `A < B < C`."""
    return metres(2, 2, np.nan, np.nan, 1, 1, 2, 3)


@pytest.fixture
def data_for_twos() -> QuantityArray:
    """Ten twos."""
    return metres(*[2] * 10)


@pytest.fixture
def na_value(dtype: QuantityDtype) -> float:
    return dtype.na_value


@pytest.fixture
def na_cmp() -> Callable[[object, object], bool]:
    """Whether two elements are both missing."""
    return lambda left, right: bool(pd.isna(left) and pd.isna(right))


class TestDtype(base.BaseDtypeTests):
    pass


class TestInterface(base.BaseInterfaceTests):
    pass


class TestConstructors(base.BaseConstructorsTests):
    pass


class TestGetitem(base.BaseGetitemTests):
    pass


class TestSetitem(base.BaseSetitemTests):
    pass


class TestMissing(base.BaseMissingTests):
    pass


class TestPrinting(base.BasePrintingTests):
    pass


class TestCasting(base.BaseCastingTests):
    pass


class TestReshaping(base.BaseReshapingTests):
    pass


class TestIndex(base.BaseIndexTests):
    pass


class TestArithmeticOps(base.BaseArithmeticOpsTests):
    def _get_expected_exception(self, op_name: str, obj: object, other: object):
        # Quantities have no other operators, and a column of objects does not name its unit.
        operator = op_name.strip("_").removeprefix("r")
        if getattr(other, "dtype", None) == object:
            return TypeError
        if operator == "pow":
            return UnitError  # An exponent has no dimension.
        return None if operator in {"add", "sub", "mul", "truediv"} else TypeError

    def _cast_pointwise_result(self, op_name: str, obj, other, pointwise_result):
        # pandas leaves results in another unit, such as m^2, in a column of objects.
        first = np.asarray(pointwise_result).flat[0]
        return pointwise_result.astype(QuantityDtype(first.unit))


class TestComparisonOps(base.BaseComparisonOpsTests):
    @pytest.fixture(params=[operator.eq, operator.ne])
    def comparison_op(self, request: pytest.FixtureRequest):
        """Only these: pandas compares the results with those of single quantities, which have no
        `<`."""
        return request.param


class TestUnaryOps(base.BaseUnaryOpsTests):
    pass


class TestMethods(base.BaseMethodsTests):
    pass


class TestGroupby(base.BaseGroupbyTests):
    def test_in_numeric_groupby(self, data_for_grouping: QuantityArray):
        # pandas expects that only numeric columns have a sum. Quantities do, but `numeric_only`
        # leaves them out.
        table = pd.DataFrame({"key": [1, 1, 1, 1, 2, 2, 2, 3], "length": data_for_grouping})
        assert table.groupby("key").sum()["length"].dtype == data_for_grouping.dtype
        assert table.groupby("key").sum(numeric_only=True).columns.empty


class TestReduce(base.BaseReduceTests):
    def _supports_reduction(self, ser: pd.Series, op_name: str) -> bool:
        return op_name not in {"prod", "skew", "kurt", "any", "all"}

    def check_reduce(self, ser: pd.Series, op_name: str, skipna: bool):
        # The magnitudes reduce like a column of numbers.
        numbers = pd.Series(ser.array.quantity.magnitude)
        if op_name == "count":
            assert ser.count() == numbers.count()
        else:
            result = getattr(ser, op_name)(skipna=skipna)
            assert result.magnitude == getattr(numbers, op_name)(skipna=skipna)

    def _get_expected_reduction_dtype(self, arr: QuantityArray, op_name: str, skipna: bool):
        return QuantityDtype("m^2") if op_name == "var" else arr.dtype


class TestAccumulate(base.BaseAccumulateTests):
    def _supports_accumulation(self, ser: pd.Series, op_name: str) -> bool:
        return op_name != "cumprod"

    def check_accumulate(self, ser: pd.Series, op_name: str, skipna: bool):
        numbers = pd.Series(ser.array.quantity.magnitude)
        result = getattr(ser, op_name)(skipna=skipna)
        assert result.dtype == ser.dtype
        expected = getattr(numbers, op_name)(skipna=skipna)
        assert result.array.quantity.magnitude.tolist() == expected.tolist()
