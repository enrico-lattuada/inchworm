"""NumPy's functions, other than ufuncs, on quantities."""

from collections.abc import Callable
from typing import Any

import numpy as np
import pytest

from inchworm_core.quantities import _numpy_functions
from inchworm_quantities import Quantity, QuantityError, UnitError, get_default_registry

Q = Quantity
LENGTHS = Q(np.array([1.0, 2.0, 4.0]), "m")
READINGS = Q(np.array([20.0, 22.0]), "degC")

# A call of each way a function can treat units, with the result's magnitude and unit (`None` for
# a plain number).
ACCEPTED: dict[str, tuple[Callable[[], Any], Any, str | None]] = {
    "a shape": (lambda: np.shape(LENGTHS), (3,), None),
    "an index": (lambda: np.argmax(LENGTHS), 2, None),
    "the same unit": (lambda: np.sort(Q(np.array([3.0, 1.0]), "m")), [1.0, 3.0], "m"),
    "a mean": (lambda: np.mean(LENGTHS), 7 / 3, "m"),
    "a mean of readings": (lambda: np.mean(READINGS), 21, "degC"),
    "a maximum of readings": (lambda: np.max(READINGS), 22, "degC"),
    "a sum": (lambda: np.sum(LENGTHS), 7, "m"),
    "a running sum": (lambda: np.cumsum(LENGTHS), [1.0, 3.0, 7.0], "m"),
    "a spread": (lambda: np.ptp(LENGTHS), 3, "m"),
    "a spread of readings": (lambda: np.std(READINGS), 1, "K"),
    "differences of readings": (lambda: np.diff(READINGS), [2.0], "K"),
    "a squared spread": (lambda: np.var(READINGS), 1, "K^2"),
    "a join, converted": (
        lambda: np.concatenate([Q(np.array([1.0]), "km"), Q(np.array([500.0]), "m")]),
        [1.0, 0.5],
        "km",
    ),
    "a join of readings": (lambda: np.stack([READINGS, READINGS]), [[20, 22], [20, 22]], "degC"),
    "a choice": (
        lambda: np.where(np.array([True, False, True]), LENGTHS, Q(np.zeros(3), "km")),
        [1.0, 0.0, 4.0],
        "m",
    ),
    "bounds": (lambda: np.clip(LENGTHS, Q(1.5, "m"), Q(0.003, "km")), [1.5, 2.0, 3.0], "m"),
    "one bound": (lambda: np.clip(LENGTHS, None, Q(2, "m")), [1.0, 2.0, 2.0], "m"),
}

# A call that fails, with the error it raises.
REJECTED: dict[str, tuple[Callable[[], Any], type[Exception]]] = {
    "a sum of readings": (lambda: np.sum(READINGS), QuantityError),
    "a join of two kinds": (lambda: np.concatenate([LENGTHS, Q(np.ones(1), "s")]), UnitError),
    "a join of a reading and a difference": (
        lambda: np.concatenate([READINGS, Q(np.ones(1), "K")]),
        QuantityError,
    ),
    "a plain bound": (lambda: np.clip(LENGTHS, 0, 3), UnitError),
    "a function not in the table": (lambda: np.dot(LENGTHS, LENGTHS), TypeError),
    "out=": (lambda: np.sum(LENGTHS, out=np.empty(())), TypeError),
    "initial=": (lambda: np.sum(LENGTHS, initial=1), TypeError),
    "prepend=": (lambda: np.diff(LENGTHS, prepend=0), TypeError),
    "mean=": (lambda: np.std(LENGTHS, mean=0.5), TypeError),
    "a quantity by keyword": (lambda: np.mean(a=LENGTHS), TypeError),
    "a quantity elsewhere": (lambda: np.percentile(np.arange(3.0), Q(50, "1")), TypeError),
}


def test_every_function_in_the_table_is_numpy_s_once():
    names = [name for name, _ in _numpy_functions]
    assert len(names) == len(set(names))
    for name in names:
        assert hasattr(getattr(np, name), "_implementation"), name  # dispatches to quantities


@pytest.mark.parametrize("case", ACCEPTED.values(), ids=ACCEPTED.keys())
def test_accepted(case: tuple[Callable[[], Any], Any, str | None]):
    call, magnitude, unit = case
    result = call()
    if unit is None:
        assert not isinstance(result, Quantity), result
        np.testing.assert_array_equal(result, magnitude)
    else:
        assert isinstance(result, Quantity), result
        assert result.unit == get_default_registry().parse(unit)
        np.testing.assert_allclose(result.magnitude, magnitude)


@pytest.mark.parametrize("case", REJECTED.values(), ids=REJECTED.keys())
def test_rejected(case: tuple[Callable[[], Any], type[Exception]]):
    call, error = case
    with pytest.raises(error):
        call()


def test_other_arguments_pass_through():
    table = Q(np.ones((2, 3)), "m")
    summed = np.sum(table, axis=0)
    np.testing.assert_array_equal(summed.magnitude, [2.0, 2.0, 2.0])
    np.testing.assert_array_equal(np.percentile(LENGTHS, 50).magnitude, 2.0)


def test_another_type_with_its_own_functions_is_left_to_it():
    class Other:
        def __array_function__(self, *args: Any, **kwargs: Any) -> str:
            return "handled by Other"

    assert np.concatenate([LENGTHS, Other()]) == "handled by Other"
