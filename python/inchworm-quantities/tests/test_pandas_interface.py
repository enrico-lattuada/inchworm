"""pandas' own tests for extension arrays, run on columns of quantities."""

from collections.abc import Callable

import numpy as np
import pandas as pd
import pytest

# Fixtures that the tests of pandas ask for by name.
from pandas.conftest import using_nan_is_na  # noqa: F401
from pandas.tests.extension import base
from pandas.tests.extension.conftest import (  # noqa: F401
    all_data,
    as_array,
    as_frame,
    as_series,
    box_in_series,
    data_repeated,
    fillna_method,
    invalid_scalar,
    use_numpy,
)

from inchworm_quantities import Quantity
from inchworm_quantities.pandas import QuantityArray, QuantityDtype

# Tests of pandas that fail until columns support what they use. One that starts to pass fails the
# run, as a reminder to remove it from here.
WAITING = {
    "test_contains": "comparing columns",
    "test_setitem_mask_boolean_array_with_na": "comparing columns",
    "test_setitem_2d_values": "comparing columns",
    "test_loc_setitem_with_expansion_retains_ea_dtype": "finding unique values",
    "test_merge_on_extension_array": "finding unique values",
    "test_merge_on_extension_array_duplicates": "finding unique values",
}


@pytest.fixture(autouse=True)
def expect_failure_while_waiting(request: pytest.FixtureRequest):
    feature = WAITING.get(request.node.originalname)
    if feature is not None:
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
