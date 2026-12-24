"""Magnitudes other than float: arrays, fractions, NumPy scalars."""

import copy
import math
import subprocess
import sys
from collections.abc import Callable
from fractions import Fraction
from typing import Any

import numpy as np
import pytest

from inchworm_quantities import (
    CompatRule,
    Quantity,
    QuantityError,
    UnitError,
    allow,
    get_default_registry,
)

Operation = Callable[[Callable[[float, str], Quantity]], Quantity]

# Each operation builds its quantities with `make`, so it runs once with float magnitudes and once
# with arrays of them.
OPERATIONS: dict[str, Operation] = {
    "to": lambda make: make(1.5, "km").to("m"),
    "to, with an offset": lambda make: make(20, "degC").to("degF"),
    "add, converting": lambda make: make(1, "km") + make(500, "m"),
    "sub, converting": lambda make: make(1, "km") - make(500, "m"),
    "reading plus difference": lambda make: make(20, "degC") + make(5, "delta_degC"),
    "difference plus reading": lambda make: make(5, "delta_degC") + make(20, "degC"),
    "reading minus reading": lambda make: make(20, "degC") - make(68, "degF"),
    "mul": lambda make: make(3, "km") * make(2, "h"),
    "div": lambda make: make(3, "km") / make(2, "h"),
    "mul by a number": lambda make: make(3, "km") * 2,
    "div by a number": lambda make: make(3, "km") / 2,
    "number times": lambda make: 2 * make(3, "km"),
    "number over": lambda make: 2 / make(4, "s"),
    "neg": lambda make: -make(3, "km"),
    "pos, of a reading": lambda make: +make(-20, "degC"),
    "abs": lambda make: abs(make(-3, "km")),
    "power": lambda make: make(3, "km") ** 2,
    "fraction as exponent": lambda make: make(4, "m^2") ** Fraction(1, 2),
    "ratio to an inexact power": lambda make: make(400, "%") ** 0.5,
    "ratio as exponent": lambda make: 0.5 ** make(200, "%"),
}

# Operations that fail, with the error that they raise.
FAILURES: dict[str, Operation] = {
    "reading plus reading": lambda make: make(20, "degC") + make(5, "degC"),
    "difference minus reading": lambda make: make(5, "delta_degC") - make(20, "degC"),
    "scaled reading": lambda make: make(20, "degC") * 2,
    "negated reading": lambda make: -make(20, "degC"),
    "absolute value of a reading": lambda make: abs(make(-20, "degC")),
    "power of a reading": lambda make: make(20, "degC") ** 2,
    "length as exponent": lambda make: 2 ** make(2, "m"),
    "incompatible": lambda make: make(1, "m") + make(1, "s"),
    "partially compatible": lambda make: make(1, "rad/s").to("1/s"),
}


def floats(magnitude: float, unit: str) -> Quantity:
    return Quantity(magnitude, unit)


def arrays(magnitude: float, unit: str) -> Quantity:
    return Quantity(np.full(3, float(magnitude)), unit)


@pytest.mark.parametrize("operation", OPERATIONS.values(), ids=OPERATIONS.keys())
def test_arrays_follow_the_rules_of_floats(operation: Operation):
    expected = operation(floats)
    actual = operation(arrays)
    assert actual.unit == expected.unit
    np.testing.assert_array_equal(actual.magnitude, np.full(3, expected.magnitude))


@pytest.mark.parametrize("operation", FAILURES.values(), ids=FAILURES.keys())
def test_arrays_fail_as_floats_do(operation: Operation):
    with pytest.raises((QuantityError, UnitError)) as expected:
        operation(floats)
    with pytest.raises(expected.type) as actual:
        operation(arrays)
    assert str(actual.value) == str(expected.value)


def test_arrays_follow_the_policy():
    with allow(CompatRule.all_partial()):
        actual = arrays(2, "rad/s").to("1/s")
    np.testing.assert_array_equal(actual.magnitude, [2.0, 2.0, 2.0])


def test_arrays_follow_systems():
    cgs = get_default_registry().system("CGS")
    assert cgs is not None
    actual = arrays(1, "N").to_system(cgs)
    assert actual.unit == floats(1, "N").to_system(cgs).unit
    np.testing.assert_allclose(actual.magnitude, [1e5, 1e5, 1e5])


def test_magnitudes_keep_their_type():
    assert type(Quantity(2, "m").magnitude) is float
    assert type(Quantity(np.float64(2), "m").magnitude) is float
    assert type(Quantity(np.float32(2), "m").magnitude) is np.float32
    assert Quantity(Fraction(1, 3), "m").magnitude == Fraction(1, 3)
    array = np.arange(3.0)
    assert Quantity(array, "m").magnitude is array  # shared, not copied


def test_fractions_stay_exact_until_a_conversion_scales_them():
    third = Quantity(Fraction(1, 3), "m")
    half = (third + Quantity(Fraction(1, 6), "m")).magnitude
    assert type(half) is Fraction and half == Fraction(1, 2)
    assert type(third.to("m").magnitude) is Fraction
    assert type(third.to("cm").magnitude) is float
    assert Quantity(Fraction(1, 2), "km").to("m") == Quantity(500, "m")


@pytest.mark.parametrize("value", ["3", b"3", None, [1, 2], (1, 2), {"a": 1}])
def test_rejects_values_that_are_not_magnitudes(value: object):
    with pytest.raises(TypeError, match="numpy.asarray"):
        Quantity(value, "m")  # type: ignore[arg-type]


def test_rejects_a_quantity_as_a_magnitude():
    for quantity in [floats(1, "m"), arrays(1, "m")]:
        with pytest.raises(TypeError, match="q.to"):
            Quantity(quantity, "s")


def test_shape_follows_the_magnitude():
    table = Quantity(np.ones((2, 3)), "m")
    assert (table.shape, table.ndim, table.size) == ((2, 3), 2, 6)
    for scalar in [floats(1, "m"), Quantity(Fraction(1, 2), "m")]:
        assert (scalar.shape, scalar.ndim, scalar.size) == ((), 0, 1)


def test_indexing_and_iteration_keep_the_unit():
    lengths = Quantity(np.array([1.0, 2.0, 4.0]), "m")
    assert len(lengths) == 3
    assert lengths[0] == Quantity(1, "m")
    assert lengths[1:].unit == lengths.unit
    np.testing.assert_array_equal(lengths[1:].magnitude, [2.0, 4.0])
    np.testing.assert_array_equal(lengths[lengths.magnitude > 1].magnitude, [2.0, 4.0])
    assert list(lengths) == [Quantity(1, "m"), Quantity(2, "m"), Quantity(4, "m")]
    assert Quantity(np.array([20.0, 22.0]), "degC")[0] == Quantity(20, "degC")
    rows = list(Quantity(np.ones((2, 3)), "m"))
    assert [row.shape for row in rows] == [(3,), (3,)]


@pytest.mark.parametrize("use", [len, lambda q: q[0], iter], ids=["len", "index", "iter"])
def test_a_scalar_quantity_has_no_elements(use: Callable[[Quantity], object]):
    with pytest.raises(TypeError, match="scalar magnitude"):
        use(floats(1, "m"))


def test_truth_is_the_magnitude_s_for_differences():
    assert not Quantity(0, "m")
    assert not Quantity(0, "km")
    assert Quantity(2, "m")
    assert not Quantity(np.array([0.0]), "m")
    with pytest.raises(ValueError, match="ambiguous"):
        bool(Quantity(np.array([1.0, 2.0]), "m"))
    with pytest.raises(QuantityError, match="truth value"):
        bool(Quantity(0, "degC"))


def test_python_errors_propagate():
    with pytest.raises(ValueError, match="broadcast"):
        Quantity(np.arange(2.0), "m") + Quantity(np.arange(3.0), "m")


def test_an_array_on_the_left_gives_a_quantity():
    product = np.arange(3.0) * Quantity(2, "m")
    assert isinstance(product, Quantity)
    np.testing.assert_array_equal(product.magnitude, [0.0, 2.0, 4.0])
    quotient = np.arange(1.0, 4.0) / Quantity(2, "s")
    assert quotient.unit == Quantity(1, "1/s").unit


@pytest.mark.parametrize(
    "convert",
    [np.asarray, np.array, lambda q: np.array([q, q])],
    ids=["asarray", "array", "an array of quantities"],
)
def test_a_quantity_holding_an_array_does_not_become_a_plain_array(
    convert: Callable[[Quantity], object],
):
    with pytest.raises(TypeError, match="magnitude"):
        convert(arrays(1, "m"))


def test_a_single_quantity_is_one_element_of_an_array_of_objects():
    one, half = Quantity(1, "km"), Quantity(500, "m")
    boxed = np.asarray(one)
    assert boxed.shape == () and boxed.dtype == object and boxed.item() is one
    pair = np.array([one, half])
    assert pair.shape == (2,) and pair[0] is one and pair[1] is half
    assert np.asarray(one, dtype=object).item() is one
    with pytest.raises(TypeError, match="would drop its unit"):
        np.asarray(one, dtype=float)


def test_equality_is_structural_and_elementwise():
    lengths = Quantity(np.array([1.0, 2.0]), "m")
    np.testing.assert_array_equal(lengths == Quantity(np.array([1.0, 3.0]), "m"), [True, False])
    np.testing.assert_array_equal(lengths == Quantity(1, "m"), [True, False])
    np.testing.assert_array_equal(lengths != Quantity(np.array([1.0, 3.0]), "m"), [False, True])
    # In different units no element is equal, even where the lengths are.
    np.testing.assert_array_equal(
        lengths == Quantity(np.array([1.0, 2.0]), "km"), [False, False], strict=True
    )
    np.testing.assert_array_equal(
        lengths != Quantity(np.array([1.0, 2.0]), "km"), [True, True], strict=True
    )
    assert Quantity(Fraction(1, 3), "m") == Quantity(Fraction(1, 3), "m")
    assert Quantity(Fraction(1, 3), "m") != Quantity(Fraction(1, 3), "km")


def test_closeness_is_physical_and_elementwise():
    lengths = Quantity(np.array([1.0, 2.0]), "km")
    close = lengths.is_close(Quantity(np.array([1000.0, 2001.0]), "m"))
    np.testing.assert_array_equal(close, [True, False])
    np.testing.assert_array_equal(lengths.is_close(Quantity(1000, "m")), [True, False])
    readings = Quantity(np.array([0.0, 10.0]), "degC")
    np.testing.assert_array_equal(
        readings.is_close(Quantity(np.array([32.0, 50.0]), "degF")), [True, True]
    )
    assert Quantity(Fraction(1, 2), "km").is_close(Quantity(500, "m"))
    # Quantities that do not compare are not close, element by element.
    np.testing.assert_array_equal(
        lengths.is_close(Quantity(np.array([1.0, 2.0]), "s")), [False, False], strict=True
    )


def test_closeness_is_symmetric_with_an_absolute_floor():
    # Unlike `np.isclose`, `rel_tol` scales the larger magnitude, whichever comes first.
    one, more = Quantity(np.array([1.0]), "m"), Quantity(np.array([1.1]), "m")
    np.testing.assert_array_equal(one.is_close(more, rel_tol=0.095), [True])
    np.testing.assert_array_equal(more.is_close(one, rel_tol=0.095), [True])
    zero, tiny = Quantity(np.array([0.0]), "m"), Quantity(np.array([1e-9]), "m")
    np.testing.assert_array_equal(zero.is_close(tiny), [False])
    np.testing.assert_array_equal(zero.is_close(tiny, abs_tol=1e-6), [True])


def test_scalars_have_a_physical_order():
    assert Quantity(Fraction(1, 2), "km").physical_cmp(Quantity(400, "m")) == 1
    assert Quantity(Fraction(1, 2), "km").physical_cmp(Quantity(500, "m")) == 0
    assert Quantity(np.float32(1), "km").physical_cmp(Quantity(Fraction(1001), "m")) == -1
    assert Quantity(Fraction(1), "m").physical_cmp(Quantity(Fraction(1), "s")) is None
    assert Quantity(np.float32("nan"), "m").physical_cmp(Quantity(np.float32(1), "m")) is None


def test_arrays_have_no_physical_order():
    with pytest.raises(TypeError, match="np.less"):
        arrays(1, "m").physical_cmp(Quantity(1, "m"))
    with pytest.raises(TypeError, match="np.less"):
        Quantity(1, "m").physical_cmp(arrays(1, "m"))


def test_copies_copy_the_magnitude():
    array = np.arange(3.0)
    distance = Quantity(array, "m")
    for copied in [copy.copy(distance), copy.deepcopy(distance)]:
        assert copied.magnitude is not array
        np.testing.assert_array_equal(copied.magnitude, array)
        assert copied.unit == distance.unit


def test_text_forms():
    distance = Quantity(np.array([1.0, 2.0]), "km")
    assert str(distance) == "[1. 2.] km"
    assert repr(distance) == "Quantity(array([1., 2.]), 'km')"
    assert str(Quantity(Fraction(1, 2), "1")) == "1/2"


def test_importing_does_not_import_numpy():
    code = "import sys, inchworm_quantities; assert 'numpy' not in sys.modules"
    subprocess.run([sys.executable, "-c", code], check=True)


def test_numbers_and_arrays_are_operands():
    two = Quantity(2, "m")
    assert two * Fraction(1, 2) == Quantity(1, "m")
    assert Fraction(1, 2) * two == Quantity(1, "m")
    product = two * np.array([1.0, 2.0])
    assert product.unit == two.unit
    np.testing.assert_array_equal(product.magnitude, [2.0, 4.0])
    assert (two == np.array([2.0])) is False  # a quantity never equals a bare array


def objects(*elements: object) -> np.ndarray:
    """An array of objects holding `elements`, as pandas builds from a column of quantities."""
    array = np.empty(len(elements), dtype=object)
    for i, element in enumerate(elements):
        array[i] = element
    return array


def test_an_array_of_quantities_is_not_a_magnitude():
    lengths = objects(Quantity(1, "km"), Quantity(500, "m"))
    two_seconds = Quantity(2, "s")
    uses: list[Callable[[], object]] = [
        lambda: Quantity(lengths, "s"),
        lambda: Quantity(objects(2.0, Quantity(1, "m")), "s"),  # a quantity anywhere in it
        lambda: two_seconds * lengths,
        lambda: lengths * two_seconds,
        lambda: lengths / two_seconds,
        lambda: objects(Quantity(50, "%")) == Quantity(0.5, "1"),
        lambda: np.concatenate([lengths, lengths]) + two_seconds,
    ]
    for use in uses:
        with pytest.raises(TypeError, match="np.stack"):
            use()
    # Each element still works by itself, and `np.stack` makes one quantity of them.
    assert lengths.sum() == Quantity(1.5, "km")
    stacked: Any = np.stack(list(lengths))  # a quantity, which NumPy's types do not say
    np.testing.assert_array_equal(stacked.magnitude, [1.0, 0.5])


def test_an_array_of_other_objects_is_a_magnitude():
    thirds = Quantity(objects(Fraction(1, 3), Fraction(2, 3)), "m")
    assert (thirds * 3).magnitude.tolist() == [1, 2]
    assert (thirds * Quantity(3, "s")).unit == Quantity(1, "m*s").unit


@pytest.mark.parametrize(
    ("base", "exponent", "expected"),
    [
        (Quantity(3, "m"), 2, Quantity(9, "m^2")),
        (Quantity(2, "m"), -1, Quantity(0.5, "1/m")),
        (Quantity(4, "m^2"), Fraction(1, 2), Quantity(2, "m")),
        (Quantity(Fraction(1, 2), "m"), 2, Quantity(Fraction(1, 4), "m^2")),
        (Quantity(2, "m"), 0, Quantity(1, "1")),
        (Quantity(200, "%"), 2, Quantity(40_000, "%^2")),
        # Any exponent on a ratio, which converts to `1`.
        (Quantity(400, "%"), 0.5, Quantity(2, "1")),
        # An exponent can be a ratio too, on either side.
        (Quantity(3, "m"), Quantity(200, "%"), Quantity(9, "m^2")),
        (0.5, Quantity(200, "%"), Quantity(0.25, "1")),
    ],
)
def test_powers(base: Any, exponent: Any, expected: Quantity):
    assert base**exponent == expected


def test_powers_with_arrays():
    powers = Quantity(200, "%") ** np.array([1, 2])
    assert powers.unit == Quantity(1, "1").unit
    np.testing.assert_array_equal(powers.magnitude, [2, 4])
    assert (arrays(4, "m^2") ** Fraction(1, 2)).magnitude.dtype == float


def test_powers_of_floats_do_not_raise():
    # Python raises for the first, and gives a complex number for the second. NumPy does not.
    assert (Quantity(0, "m") ** -1).magnitude == math.inf
    assert math.isnan((Quantity(-8, "m^3") ** Fraction(1, 3)).magnitude)


@pytest.mark.parametrize(
    ("base", "exponent", "error", "message"),
    [
        (Quantity(2, "m"), 0.5, ValueError, "exact scalar exponent"),
        (Quantity(2, "m"), np.array([1, 2]), ValueError, "exact scalar exponent"),
        (Quantity(20, "degC"), 2, UnitError, "point unit"),
        (Quantity(2, "m"), Quantity(2, "m"), UnitError, "cannot convert"),
        (2, Quantity(2, "m"), UnitError, "cannot convert"),
        (Quantity(2, "m"), "2", TypeError, "unsupported operand"),
    ],
)
def test_refused_powers(base: Any, exponent: Any, error: type[Exception], message: str):
    with pytest.raises(error, match=message):
        base**exponent


def test_a_power_takes_no_modulus():
    with pytest.raises(ValueError, match="modulus"):
        pow(Quantity(2, "m"), 2, 3)  # type: ignore[misc]


def test_signs():
    assert abs(Quantity(-2, "m")) == Quantity(2, "m")
    assert abs(Quantity(Fraction(-1, 2), "m")) == Quantity(Fraction(1, 2), "m")
    assert +Quantity(-20, "degC") == Quantity(-20, "degC")


def test_unary_plus_copies_an_array():
    array = np.array([1.0, 2.0])
    assert not np.shares_memory((+Quantity(array, "m")).magnitude, array)
