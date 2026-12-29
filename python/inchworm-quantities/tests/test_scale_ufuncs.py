"""NumPy's ufuncs on values on scales."""

from collections.abc import Callable
from fractions import Fraction
from typing import Any

import numpy as np
import pytest

from inchworm_core.quantities import _numpy_ufuncs
from inchworm_quantities import Quantity, ScaleValue, UnitError, UnitRegistry

pytestmark = pytest.mark.usefixtures("heights_by_default")

Q = Quantity
V = ScaleValue

# The ufuncs that take values on scales.
TAKEN = sorted(name for name, _, values in _numpy_ufuncs if values)

# A call of each way a ufunc can treat values, with what it gives: a value, a quantity, or a
# plain number.
ACCEPTED: dict[str, tuple[Callable[[], Any], Callable[[], Any]]] = {
    "a value moved up": (lambda: np.add(V(1000, "aal"), Q(304.8, "m")), lambda: V(2000, "aal")),
    "a quantity and a value": (
        lambda: np.add(Q(304.8, "m"), V(1000, "aal")),
        lambda: V(2000, "aal"),
    ),
    "a value moved down": (
        lambda: np.subtract(V(1000, "aal"), Q(304.8, "m")),
        lambda: V(0, "aal"),
    ),
    "the quantity between two values": (
        lambda: np.subtract(V(1000, "aal"), V(250, "alt")),
        lambda: Q(1000, "ft"),
    ),
    "the larger of two values": (
        lambda: np.maximum(V(1000, "aal"), V(1500, "alt")),
        lambda: V(1250 / 0.3048, "aal"),
    ),
    "the smaller, element by element": (
        lambda: np.minimum(V(np.array([0.0, 2000.0]), "alt"), V(1000, "aal")),
        lambda: V(np.array([0.0, 554.8]), "alt"),
    ),
    "an order": (lambda: np.less(V(1000, "aal"), V(600, "alt")), lambda: True),
    "an order, element by element": (
        lambda: np.greater(
            V(np.array([600.0, 2000.0]), "alt"), V(np.array([1000.0, 9000.0]), "aal")
        ),
        lambda: np.array([True, False]),
    ),
    "an order of exact values": (
        lambda: np.less(V(Fraction(1, 2), "alt"), V(Fraction(3, 4), "alt")),
        lambda: True,
    ),
    "the value as it is": (lambda: np.positive(V(1000, "aal")), lambda: V(1000, "aal")),
    "a test": (lambda: np.isnan(V(np.array([0.0, np.nan]), "alt")), lambda: [False, True]),
    "the largest element": (
        lambda: np.maximum.reduce(V(np.array([0.0, 2000.0, 554.8]), "alt")),
        lambda: V(2000, "alt"),
    ),
    "the smallest along an axis": (
        lambda: np.minimum.reduce(V(np.array([[0.0, 2000.0], [554.8, 1.0]]), "alt"), axis=1),
        lambda: V(np.array([0.0, 1.0]), "alt"),
    ),
}

# A call that fails, with the error it raises and a part of its message.
REJECTED: dict[str, tuple[Callable[[], Any], type[Exception], str]] = {
    "a sum of two values": (lambda: np.add(V(1, "alt"), V(1, "alt")), TypeError, "NotImplemented"),
    "a value and a number": (lambda: np.add(V(1, "alt"), 5), TypeError, "NotImplemented"),
    "an array and a value": (lambda: np.add(np.ones(2), V(1, "alt")), TypeError, "NotImplemented"),
    "a quantity less a value": (
        lambda: np.subtract(Q(1, "m"), V(1, "alt")),
        TypeError,
        "NotImplemented",
    ),
    "a value moved by a time": (lambda: np.add(V(1, "alt"), Q(1, "s")), UnitError, "time"),
    "the larger of unrelated values": (
        lambda: np.maximum(V(1, "alt"), V(1, "pos")),
        UnitError,
        "cannot relate scales",
    ),
    "the larger of a value and a quantity": (
        lambda: np.maximum(V(1, "alt"), Q(1, "m")),
        TypeError,
        "NotImplemented",
    ),
    "an order of unrelated values": (
        lambda: np.less(V(1, "alt"), V(1, "pos")),
        UnitError,
        "cannot relate scales",
    ),
    "an order of a value and a number": (
        lambda: np.less(V(1, "alt"), 5),
        TypeError,
        "NotImplemented",
    ),
    "equality": (lambda: np.equal(V(1, "alt"), V(1, "alt")), TypeError, "is_close"),
    "inequality": (lambda: np.not_equal(V(1, "alt"), V(1, "aal")), TypeError, "is_close"),
    "a product": (lambda: np.multiply(V(1, "alt"), 2), TypeError, "NotImplemented"),
    "the opposite": (lambda: np.negative(V(1, "alt")), TypeError, "NotImplemented"),
    "a sign": (lambda: np.sign(V(1, "alt")), TypeError, "NotImplemented"),
    "a rounding": (lambda: np.rint(V(1, "alt")), TypeError, "NotImplemented"),
    "a sum of the elements": (
        lambda: np.add.reduce(V(np.ones(2), "alt")),
        TypeError,
        "NotImplemented",
    ),
    "a running maximum": (
        lambda: np.maximum.accumulate(V(np.ones(2), "alt")),
        TypeError,
        "NotImplemented",
    ),
    "out=": (
        lambda: np.maximum(V(np.ones(2), "alt"), V(1, "alt"), out=np.empty(2)),
        TypeError,
        "out= is not supported on values on scales",
    ),
    "where=": (
        lambda: np.isnan(V(np.ones(2), "alt"), where=np.array([True, False])),
        TypeError,
        "where= is not supported",
    ),
    "initial=": (
        lambda: np.maximum.reduce(V(np.ones(2), "alt"), initial=0.0),
        TypeError,
        "initial= is not supported",
    ),
    "a keyword of a sum": (
        lambda: np.add(V(1, "alt"), Q(1, "m"), dtype=float),
        TypeError,
        "dtype= is not supported by add",
    ),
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
        np.testing.assert_allclose(result.magnitude, expected.magnitude, atol=1e-9)
    else:
        assert not isinstance(result, ScaleValue | Quantity), result
        np.testing.assert_array_equal(result, expected)


def test_the_table_says_which_ufuncs_take_values():
    assert TAKEN == [
        "add",
        "fmax",
        "fmin",
        "greater",
        "greater_equal",
        "isfinite",
        "isinf",
        "isnan",
        "less",
        "less_equal",
        "maximum",
        "minimum",
        "positive",
        "subtract",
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


@pytest.mark.parametrize("name", TAKEN)
def test_a_ufunc_answers_the_same_on_another_scale(name: str):
    ufunc = getattr(np, name)
    x = V(np.array([0.0, 554.8, 2000.0, np.nan]), "alt")
    y = V(np.array([100.0, 500.0, 3000.0, 1.0]), "alt")
    step = Q(np.array([1.0, 2.0, 3.0, 4.0]), "m")
    calls: list[Callable[[ScaleValue, ScaleValue], Any]]
    if name == "add":
        calls = [lambda x, _: ufunc(x, step), lambda x, _: ufunc(step, x)]
    elif name == "subtract":
        calls = [lambda x, _: ufunc(x, step), ufunc]
    elif ufunc.nin == 1:
        calls = [lambda x, _: ufunc(x)]
    else:
        calls = [ufunc]
    for call in calls:
        here, there = call(x, y), call(x.to("aal"), y.to("aal"))
        if isinstance(here, ScaleValue):
            there = there.to("alt")
        elif isinstance(here, Quantity):
            there = there.to("m")
        check(there, here)
        check(call(x, y.to("aal")), here)  # the second value on a scale of its own


def test_the_ufuncs_are_the_operators():
    value, other = V(np.array([1000.0, 2000.0]), "aal"), V(250, "alt")
    height = Q(304.8, "m")
    check(np.add(value, height), value + height)
    check(np.add(height, value), height + value)
    check(np.subtract(value, height), value - height)
    check(np.subtract(value, other), value - other)
    check(np.positive(value), +value)


def test_float_values_give_float_values():
    moved: Any = np.add(V(1000, "aal"), Q(304.8, "m"))
    assert isinstance(moved.magnitude, float)
    larger: Any = np.maximum(V(1000, "aal"), V(1500, "alt"))
    assert isinstance(larger.magnitude, float)


def test_exact_values_stay_exact():
    larger: Any = np.maximum(V(Fraction(1, 2), "alt"), V(Fraction(3, 4), "alt"))
    assert larger.magnitude == Fraction(3, 4)
    assert isinstance(larger.magnitude, Fraction)


def test_array_operators_follow_the_ufuncs():
    value = V(1500, "alt")
    numbers = np.array([1.0, 2.0])
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = numbers + value
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = value + numbers
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = numbers - value
    heights = Q(np.array([1.0, 2.0]), "m")
    check(heights + value, V(np.array([1501.0, 1502.0]), "alt"))


@pytest.mark.parametrize("other", [np.array([1500.0]), np.float64(1500.0)], ids=["array", "scalar"])
def test_comparing_with_a_numpy_value_raises(other: Any):
    # NumPy answers `==` with its ufunc `equal`, which has no rule for a number and a value.
    value = V(1500, "alt")
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = value == other
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = other == value
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = value != other
    with pytest.raises(TypeError, match="NotImplemented"):
        _ = other != value


def test_another_type_with_its_own_ufuncs_is_left_to_it():
    class Other:
        def __array_ufunc__(self, *args: Any, **kwargs: Any) -> str:
            return "handled by Other"

    assert np.maximum(V(1, "alt"), Other()) == "handled by Other"


def test_a_ufunc_outside_the_table_is_not_taken():
    same = np.frompyfunc(lambda x: x, 1, 1)
    with pytest.raises(TypeError, match="NotImplemented"):
        same(V(1, "alt"))


def test_works_in_a_registry_that_is_not_the_default(make_heights: Callable[..., UnitRegistry]):
    other = make_heights("plant")
    alt, aal = other.parse_scale("alt"), other.parse_scale("aal")
    check(np.maximum(V(1500, alt), V(1000, aal)), V(1500, alt))
    with pytest.raises(UnitError, match="cannot mix units from registry"):
        np.maximum(V(1500, alt), V(1500, "alt"))  # the default registry's own altitude
