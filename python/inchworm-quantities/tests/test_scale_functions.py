"""NumPy's functions, other than ufuncs, on values on scales."""

from collections.abc import Callable
from typing import Any

import numpy as np
import pytest

from inchworm_core.quantities import _numpy_functions
from inchworm_quantities import Quantity, ScaleValue, UnitError

pytestmark = pytest.mark.usefixtures("heights_by_default")

Q = Quantity
V = ScaleValue

# The functions of the table that take values on scales, and those that do not.
TAKEN = sorted(name for name, values in _numpy_functions if values)
REFUSED = sorted(name for name, values in _numpy_functions if not values)


def altitudes() -> ScaleValue:
    return V(np.array([0.0, 554.8, 2000.0]), "alt")


def heights() -> ScaleValue:
    return V(np.array([1000.0, 0.0, 2000.0]), "aal")


# A call of each way a function can treat values, with what it gives: a value, a quantity, or a
# plain number.
ACCEPTED: dict[str, tuple[Callable[[], Any], Callable[[], Any]]] = {
    "a shape": (lambda: np.shape(altitudes()), lambda: (3,)),
    "an index": (lambda: np.argmax(altitudes()), lambda: 2),
    "a rearrangement": (
        lambda: np.sort(heights()),
        lambda: V(np.array([0.0, 1000.0, 2000.0]), "aal"),
    ),
    "the largest element": (lambda: np.max(heights()), lambda: V(2000, "aal")),
    "a mean": (lambda: np.mean(heights()), lambda: V(1000, "aal")),
    "a median": (lambda: np.median(altitudes()), lambda: V(554.8, "alt")),
    "a spread": (lambda: np.ptp(heights()), lambda: Q(2000, "ft")),
    "differences": (lambda: np.diff(altitudes()), lambda: Q(np.array([554.8, 1445.2]), "m")),
    "a standard deviation": (
        lambda: np.std(V(np.array([1000.0, 3000.0]), "aal")),
        lambda: Q(1000, "ft"),
    ),
    "a variance": (
        lambda: np.var(V(np.array([1000.0, 3000.0]), "aal")),
        lambda: Q(1e6, "ft^2"),
    ),
    "a join, read on the first scale": (
        lambda: np.concatenate([V(np.array([0.0]), "alt"), V(np.array([1000.0]), "aal")]),
        lambda: V(np.array([0.0, 554.8]), "alt"),
    ),
    "a join of single values": (
        lambda: np.stack([V(1000, "aal"), V(250, "alt")]),
        lambda: V(np.array([1000.0, 0.0]), "aal"),
    ),
    "a choice": (
        lambda: np.where(np.array([True, False, True]), altitudes(), heights()),
        lambda: V(np.array([0.0, 250.0, 2000.0]), "alt"),
    ),
    "bounds": (
        lambda: np.clip(altitudes(), V(1000, "aal"), V(1500, "alt")),
        lambda: V(np.array([554.8, 554.8, 1500.0]), "alt"),
    ),
    "one bound": (
        lambda: np.clip(altitudes(), None, V(1500, "alt")),
        lambda: V(np.array([0.0, 554.8, 1500.0]), "alt"),
    ),
}

# A call that fails, with the error it raises and a part of its message.
REJECTED: dict[str, tuple[Callable[[], Any], type[Exception], str]] = {
    "a sum": (lambda: np.sum(altitudes()), TypeError, "sum takes no value on a scale"),
    "a count of what is not zero": (
        lambda: np.count_nonzero(altitudes()),
        TypeError,
        "would depend on the scale",
    ),
    "a rounding": (lambda: np.round(altitudes()), TypeError, "would depend on the scale"),
    "no difference at all": (lambda: np.diff(altitudes(), n=0), TypeError, "n=0"),
    "no difference at all, by position": (lambda: np.diff(altitudes(), 0), TypeError, "n=0"),
    "a join of unrelated values": (
        lambda: np.concatenate([altitudes(), V(np.ones(1), "pos")]),
        UnitError,
        "cannot relate scales",
    ),
    "a join with numbers": (
        lambda: np.concatenate([altitudes(), np.ones(1)]),
        TypeError,
        "together with ndarray, which is on no scale",
    ),
    "a join of numbers with values": (
        lambda: np.concatenate([np.ones(1), altitudes()]),
        TypeError,
        "together with ndarray",
    ),
    "a join with a quantity": (
        lambda: np.concatenate([altitudes(), Q(np.ones(1), "m")]),
        TypeError,
        "no implementation found",
    ),
    "a join of a quantity with values": (
        lambda: np.concatenate([Q(np.ones(1), "m"), altitudes()]),
        TypeError,
        "no implementation found",
    ),
    "a plain bound": (lambda: np.clip(altitudes(), 0, 3), TypeError, "together with int"),
    "a function not in the table": (
        lambda: np.dot(altitudes(), altitudes()),
        TypeError,
        "no implementation found",
    ),
    "out=": (lambda: np.mean(altitudes(), out=np.empty(())), TypeError, "out= is not supported"),
    "initial=": (lambda: np.max(altitudes(), initial=0), TypeError, "initial= is not supported"),
    "prepend=": (lambda: np.diff(altitudes(), prepend=0), TypeError, "prepend= is not supported"),
    "mean=": (lambda: np.std(altitudes(), mean=5.0), TypeError, "mean= is not supported"),
    "a value by keyword": (lambda: np.mean(a=altitudes()), TypeError, "given by position"),
    "a value elsewhere": (
        lambda: np.percentile(np.arange(3.0), V(50, "alt")),
        TypeError,
        "given by position",
    ),
    "a value as a condition": (
        lambda: np.where(altitudes(), altitudes(), altitudes()),
        TypeError,
        "given by position",
    ),
}

# How to call a function that needs more than the values `x` and `y`; any other is `f(x)`.
CALLS: dict[str, Callable[[Any, Any], Any]] = {
    "reshape": lambda x, y: np.reshape(x, (2, 2)),
    "expand_dims": lambda x, y: np.expand_dims(x, 0),
    "moveaxis": lambda x, y: np.moveaxis(x, 0, 0),
    "swapaxes": lambda x, y: np.swapaxes(x, 0, 0),
    "broadcast_to": lambda x, y: np.broadcast_to(x, (2, 4)),
    "fliplr": lambda x, y: np.fliplr(np.reshape(x, (2, 2))),
    "flipud": lambda x, y: np.flipud(np.reshape(x, (2, 2))),
    "rot90": lambda x, y: np.rot90(np.reshape(x, (2, 2))),
    "roll": lambda x, y: np.roll(x, 1),
    "take": lambda x, y: np.take(x, [0, 2]),
    "repeat": lambda x, y: np.repeat(x, 2),
    "tile": lambda x, y: np.tile(x, 2),
    "partition": lambda x, y: np.partition(x, 1),
    "percentile": lambda x, y: np.percentile(x, 30),
    "nanpercentile": lambda x, y: np.nanpercentile(x, 30),
    "quantile": lambda x, y: np.quantile(x, 0.3),
    "nanquantile": lambda x, y: np.nanquantile(x, 0.3),
    "concatenate": lambda x, y: np.concatenate([x, y]),
    "stack": lambda x, y: np.stack([x, y]),
    "hstack": lambda x, y: np.hstack([x, y]),
    "vstack": lambda x, y: np.vstack([x, y]),
    "dstack": lambda x, y: np.dstack([x, y]),
    "column_stack": lambda x, y: np.column_stack([x, y]),
    "append": lambda x, y: np.append(x, y),
    "where": lambda x, y: np.where(np.array([True, False, True, False]), x, y),
    "clip": lambda x, y: np.clip(x, y[0], y[2]),
}


def check(result: Any, expected: Any) -> None:
    """Asserts that `result` is what `expected` is: a value on its scale, a quantity in its
    unit, or a plain number, with its magnitude."""
    if isinstance(expected, ScaleValue):
        assert isinstance(result, ScaleValue), result
        assert result.scale == expected.scale
        np.testing.assert_allclose(result.magnitude, expected.magnitude, atol=1e-9)
    elif isinstance(expected, Quantity):
        assert isinstance(result, Quantity), result
        assert result.unit == expected.unit
        np.testing.assert_allclose(result.magnitude, expected.magnitude, atol=1e-6)
    else:
        assert not isinstance(result, ScaleValue | Quantity), result
        np.testing.assert_array_equal(result, expected)


def test_the_table_says_which_functions_take_no_value():
    assert REFUSED == [
        "argwhere",
        "around",
        "count_nonzero",
        "cumsum",
        "cumulative_sum",
        "flatnonzero",
        "nancumsum",
        "nansum",
        "nonzero",
        "round",
        "sum",
    ]


@pytest.mark.parametrize("case", ACCEPTED.values(), ids=ACCEPTED.keys())
def test_accepted(case: tuple[Callable[[], Any], Callable[[], Any]]):
    call, expected = case
    check(call(), expected())


@pytest.mark.parametrize("case", REJECTED.values(), ids=REJECTED.keys())
def test_rejected(case: tuple[Callable[[], Any], type[Exception], str]):
    call, error, message = case
    with pytest.raises(error, match=message):
        call()


@pytest.mark.parametrize("name", REFUSED)
def test_a_function_whose_answer_depends_on_the_scale_is_refused(name: str):
    with pytest.raises(TypeError, match=f"{name} takes no value on a scale.*since_scale_zero"):
        getattr(np, name)(altitudes())


@pytest.mark.parametrize("name", TAKEN)
def test_a_function_answers_the_same_on_another_scale(name: str):
    function = getattr(np, name)
    call: Callable[[Any, Any], Any] = CALLS.get(name, lambda x, y: function(x))
    x = V(np.array([0.0, 554.8, 2000.0, -30.0]), "alt")
    y = V(np.array([100.0, 500.0, 3000.0, 1.0]), "alt")
    here, there = call(x, y), call(x.to("aal"), y.to("aal"))
    if isinstance(here, ScaleValue):
        there = there.to("alt")
    elif isinstance(here, Quantity):
        there = there.to(here.unit)
    check(there, here)
    check(call(x, y.to("aal")), here)  # the second value on a scale of its own


def test_other_arguments_pass_through():
    table = V(np.array([[0.0, 2000.0], [554.8, 1000.0]]), "alt")
    check(np.mean(table, axis=0), V(np.array([277.4, 1500.0]), "alt"))
    check(np.diff(altitudes(), n=2), Q(np.array([890.4]), "m"))
    check(np.percentile(altitudes(), 50), V(554.8, "alt"))


def test_another_type_with_its_own_functions_is_left_to_it():
    class Other:
        def __array_function__(self, *args: Any, **kwargs: Any) -> str:
            return "handled by Other"

    assert np.concatenate([altitudes(), Other()]) == "handled by Other"
