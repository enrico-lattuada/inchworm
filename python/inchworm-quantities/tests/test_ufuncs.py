"""NumPy's ufuncs on quantities."""

import math
from collections.abc import Callable
from fractions import Fraction
from typing import Any

import numpy as np
import pytest

from inchworm_core.quantities import _numpy_ufuncs
from inchworm_quantities import (
    CompatRule,
    Quantity,
    QuantityError,
    UnitError,
    UnitRegistry,
    allow,
    get_default_registry,
)

Q = Quantity

# A call of each way a ufunc can treat units, with each result's magnitude and unit (`None` for a
# plain number).
ACCEPTED: dict[str, tuple[Callable[[], Any], list[tuple[Any, str | None]]]] = {
    "product": (lambda: np.multiply(Q(3, "km"), Q(2, "h")), [(6, "km*h")]),
    "quotient": (lambda: np.divide(Q(3, "km"), Q(2, "h")), [(1.5, "km/h")]),
    "power": (lambda: np.sqrt(Q(4, "m^2")), [(2, "m")]),
    "positive reading": (lambda: np.positive(Q(20, "degC")), [(20, "degC")]),
    "exact exponent": (lambda: np.power(Q(2, "m"), 3), [(8, "m^3")]),
    "fraction exponent": (lambda: np.power(Q(4, "m^2"), Fraction(1, 2)), [(2, "m")]),
    "array exponent": (
        lambda: np.power(Q(200, "%"), np.array([1, 2])),
        [(np.array([2.0, 4.0]), "1")],
    ),
    "inexact exponent of a ratio": (lambda: np.power(Q(400, "%"), 0.5), [(2, "1")]),
    "quantity as exponent": (lambda: np.power(Q(2, "m"), Q(300, "%")), [(8, "m^3")]),
    "fraction exponent of an array": (
        lambda: np.power(Q(np.array([4.0, 9.0]), "m^2"), Fraction(1, 2)),
        [(np.array([2.0, 3.0]), "m")],
    ),
    "sum": (lambda: np.add(Q(20, "degC"), Q(5, "K")), [(25, "degC")]),
    "difference": (lambda: np.subtract(Q(25, "degC"), Q(68, "degF")), [(5, "K")]),
    "extremum": (lambda: np.maximum(Q(1, "km"), Q(500, "m")), [(1, "km")]),
    "same kind": (lambda: np.hypot(Q(3, "m"), Q(400, "cm")), [(5, "m")]),
    "comparison": (lambda: np.less(Q(1, "km"), Q(999, "m")), [(False, None)]),
    "floor divide": (lambda: np.floor_divide(Q(7, "m"), Q(200, "cm")), [(3, None)]),
    "divmod": (lambda: np.divmod(Q(7, "m"), Q(200, "cm")), [(3, None), (1, "m")]),
    "test": (lambda: np.isnan(Q(20, "degC")), [(False, None)]),
    "sign": (lambda: np.sign(Q(-5, "m")), [(-1, None)]),
    "copysign": (lambda: np.copysign(Q(5, "m"), -1), [(-5, "m")]),
    "ldexp": (lambda: np.ldexp(Q(3, "m"), 2), [(12, "m")]),
    "heaviside": (lambda: np.heaviside(Q(-1, "m"), 0.5), [(0, None)]),
    "trigonometric": (lambda: np.sin(Q(90, "deg")), [(1, None)]),
    "trigonometric of a ratio": (lambda: np.sin(Q(50, "%")), [(math.sin(0.5), None)]),
    "inverse trigonometric": (lambda: np.arcsin(Q(1, "1")), [(math.pi / 2, None)]),
    "arctan2": (lambda: np.arctan2(Q(1, "km"), Q(1000, "m")), [(math.pi / 4, None)]),
    "dimensionless": (lambda: np.exp(Q(5, "%")), [(math.exp(0.05), None)]),
    "dimensionless, two": (
        lambda: np.logaddexp(Q(0, "1"), Q(0, "1")),
        [(math.log(2), None)],
    ),
    "dimensionless, two results": (lambda: np.modf(Q(250, "%")), [(0.5, None), (2, None)]),
}

# A call that fails, with the error it raises.
REJECTED: dict[str, tuple[Callable[[], Any], type[Exception]]] = {
    "product of a reading": (lambda: np.multiply(Q(20, "degC"), Q(2, "m")), QuantityError),
    "power of a reading": (lambda: np.sqrt(Q(20, "degC")), QuantityError),
    "inexact exponent": (lambda: np.power(Q(2, "m"), 0.5), ValueError),
    "array exponent": (lambda: np.power(Q(2, "m"), np.array([1, 2])), ValueError),
    "exact exponent of a reading": (lambda: np.power(Q(20, "degC"), 2), QuantityError),
    "exponent with a dimension": (lambda: np.power(Q(2, "m"), Q(2, "m")), UnitError),
    "sum of readings": (lambda: np.add(Q(20, "degC"), Q(5, "degC")), QuantityError),
    "extremum of two kinds": (lambda: np.maximum(Q(1, "m"), Q(1, "s")), UnitError),
    "a reading and a difference": (lambda: np.less(Q(20, "degC"), Q(5, "K")), QuantityError),
    "comparison of two kinds": (lambda: np.equal(Q(1, "m"), Q(1, "s")), UnitError),
    "sign of a reading": (lambda: np.sign(Q(-5, "degC")), QuantityError),
    "trigonometric of a length": (lambda: np.sin(Q(1, "m")), QuantityError),
    "dimensionless, an angle": (lambda: np.exp(Q(30, "deg")), UnitError),
    "dimensionless, a length": (lambda: np.exp(Q(1, "m")), UnitError),
    "a length and a plain number": (lambda: np.add(Q(1, "m"), 0), UnitError),
    "a rejected ufunc": (lambda: np.bitwise_and(Q(1, "m"), 1), TypeError),
    "a conversion of angles": (lambda: np.deg2rad(Q(30, "deg")), TypeError),
}


def check(result: Any, expected: tuple[Any, str | None]) -> None:
    """Asserts that `result` has the `expected` magnitude and unit, or is a number without one."""
    magnitude, unit = expected
    if unit is None:
        assert not isinstance(result, Quantity), result
        np.testing.assert_allclose(result, magnitude, atol=1e-15)
    else:
        assert isinstance(result, Quantity), result
        assert result.unit == get_default_registry().parse(unit)
        np.testing.assert_allclose(result.magnitude, magnitude, atol=1e-15)


def test_a_fraction_does_not_make_an_array_of_objects():
    sides: Any = np.power(Q(np.array([4.0, 9.0]), "m^2"), Fraction(1, 2))
    assert sides.magnitude.dtype == float


def test_every_numpy_ufunc_is_in_the_table_once():
    names = [name for name, *_ in _numpy_ufuncs]
    assert len(names) == len(set(names))
    ufuncs = {ufunc.__name__ for ufunc in vars(np).values() if isinstance(ufunc, np.ufunc)}
    assert ufuncs == set(names)


@pytest.mark.parametrize("case", ACCEPTED.values(), ids=ACCEPTED.keys())
def test_accepted(case: tuple[Callable[[], Any], list[tuple[Any, str | None]]]):
    call, expected = case
    results = call()
    if len(expected) == 1:
        results = (results,)
    assert len(results) == len(expected)
    for result, each in zip(results, expected, strict=True):
        check(result, each)


@pytest.mark.parametrize("case", REJECTED.values(), ids=REJECTED.keys())
def test_rejected(case: tuple[Callable[[], Any], type[Exception]]):
    call, error = case
    with pytest.raises(error):
        call()


def test_arguments_are_normalised():
    check(np.exp(Q(5, "%")), (math.exp(0.05), None))
    check(np.exp(Q(1, "mm/m")), (math.exp(0.001), None))
    check(np.sin(Q(30, "deg")), (0.5, None))
    check(np.cos(Q(np.array([0.0, 180.0]), "deg")), (np.array([1.0, -1.0]), None))


def test_a_policy_permits_partially_compatible_kinds():
    with allow(CompatRule.all_partial()):
        check(np.exp(Q(90, "deg")), (math.exp(math.pi / 2), None))


def test_float_magnitudes_give_float_quantities():
    assert np.sqrt(Q(4.0, "m^2")) == Q(2.0, "m")


def test_reductions_keep_the_unit():
    lengths = Q(np.array([1.0, 2.0, 3.0]), "m")
    check(np.add.reduce(lengths), (6, "m"))
    check(np.maximum.reduce(Q(np.array([20.0, 30.0]), "degC")), (30, "degC"))
    check(np.add.accumulate(lengths), (np.array([1.0, 3.0, 6.0]), "m"))
    with pytest.raises(QuantityError):
        np.add.reduce(Q(np.array([20.0, 30.0]), "degC"))  # a sum of readings


@pytest.mark.parametrize(
    "call",
    [
        lambda q: np.multiply.reduce(q),
        lambda q: np.add.outer(q, q),
        lambda q: np.add(q, q, out=np.empty(3)),
        lambda q: np.add(q, q, where=np.array([True, False, True])),
        lambda q: np.add.reduce(q, initial=1.0),
    ],
    ids=["multiply.reduce", "outer", "out=", "where=", "initial="],
)
def test_unsupported_methods_and_arguments(call: Callable[[Quantity], Any]):
    with pytest.raises(TypeError):
        call(Q(np.ones(3), "m"))


def test_array_operators_follow_the_ufuncs():
    with pytest.raises(UnitError):
        np.arange(3.0) + Q(2, "m")


def test_another_type_with_its_own_ufuncs_is_left_to_it():
    class Other:
        def __array_ufunc__(self, *args: Any, **kwargs: Any) -> str:
            return "handled by Other"

    assert np.add(Q(1, "m"), Other()) == "handled by Other"


def test_trigonometry_works_in_any_registry():
    other = UnitRegistry.standard()  # not the default registry
    check(np.sin(Q(90, other.parse("deg"))), (1, None))
