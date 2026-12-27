"""The public `inchworm_quantities` package."""

import copy
import datetime
import operator
import unittest.mock
from collections.abc import Callable
from typing import Any

import pytest

from inchworm_quantities import (
    Quantity,
    QuantityError,
    System,
    UnitError,
    UnitRegistry,
    get_default_registry,
    set_default_registry,
)


@pytest.fixture(scope="module")
def ureg() -> UnitRegistry:
    return UnitRegistry.standard()


def q(ureg: UnitRegistry, magnitude: float, unit: str) -> Quantity:
    return Quantity(magnitude, ureg.parse(unit))


def test_holds_a_magnitude_and_a_unit(ureg: UnitRegistry):
    quantity = q(ureg, 5, "km")
    assert quantity.magnitude == 5.0
    assert quantity.unit == ureg.parse("km")


def test_converts(ureg: UnitRegistry):
    assert q(ureg, 5, "km").to(ureg.parse("m")) == q(ureg, 5000, "m")


def test_arithmetic(ureg: UnitRegistry):
    km, m = q(ureg, 1, "km"), q(ureg, 500, "m")
    assert (km + m).is_close(q(ureg, 1.5, "km"))
    assert (km - m).is_close(q(ureg, 0.5, "km"))
    assert km * 2 == 2 * km == q(ureg, 2, "km")
    assert km / 4 == q(ureg, 0.25, "km")
    assert -km == q(ureg, -1, "km")
    assert (km / q(ureg, 2, "h")).unit == ureg.parse("km/h")
    assert (km / ureg.parse("h")) == q(ureg, 1, "km/h")
    assert 2 / q(ureg, 4, "s") == q(ureg, 0.5, "1/s")


def test_readings_and_differences(ureg: UnitRegistry):
    reading = q(ureg, 20, "°C") + q(ureg, 9, "delta_degF")
    assert reading.is_close(q(ureg, 25, "°C"))
    with pytest.raises(QuantityError, match="two readings"):
        q(ureg, 20, "°C") + q(ureg, 10, "°C")
    with pytest.raises(QuantityError, match="scale a reading"):
        q(ureg, 20, "°C") * 2


def test_unit_errors_raise_unit_error(ureg: UnitRegistry):
    with pytest.raises(UnitError):
        q(ureg, 1, "m") + q(ureg, 1, "s")
    with pytest.raises(UnitError):
        q(ureg, 1, "m").to(ureg.parse("s"))
    with pytest.raises(UnitError, match="point unit"):
        q(ureg, 1, "m") * ureg.parse("°C")


def test_other_operands_are_not_supported(ureg: UnitRegistry):
    with pytest.raises(TypeError):
        _ = q(ureg, 1, "m") + 1  # type: ignore[operator]
    with pytest.raises(TypeError):
        _ = q(ureg, 1, "m") * "m"  # type: ignore[operator]


def test_equality_is_structural_and_closeness_physical(ureg: UnitRegistry):
    assert q(ureg, 1, "km") != q(ureg, 1000, "m")
    assert q(ureg, 1, "km").is_close(q(ureg, 1000, "m"))
    assert q(ureg, 0, "°C").is_close(q(ureg, 32, "°F"))
    assert q(ureg, 1, "km").physical_cmp(q(ureg, 500, "m")) == 1
    assert q(ureg, 1, "m").physical_cmp(q(ureg, 1, "s")) is None


def test_has_no_ordering_and_no_hash(ureg: UnitRegistry):
    with pytest.raises(TypeError):
        _ = q(ureg, 1, "km") < q(ureg, 2, "km")  # type: ignore[operator]
    with pytest.raises(TypeError):
        hash(q(ureg, 1, "km"))


def test_text_forms(ureg: UnitRegistry):
    quantity = Quantity.parse("9.81 m/s^2", registry=ureg)
    assert quantity == q(ureg, 9.81, "m/s^2")
    assert str(quantity) == "9.81 m/s^2"
    assert repr(quantity) == "Quantity('9.81 m/s^2')"
    assert f"{quantity:.3f}" == "9.810 m/s^2"
    assert f"{quantity:#}" == "9.81 m/s\u00b2"
    assert f"{Quantity(3, ureg.parse('1')):.1f}" == "3.0"
    with pytest.raises(QuantityError, match="magnitude"):
        Quantity.parse("abc m", registry=ureg)


def test_format_with_no_spec_returns_str(ureg: UnitRegistry):
    quantity = Quantity.parse("1 m", registry=ureg)
    assert format(quantity) == str(quantity)
    assert f"{quantity}" == str(quantity)


def test_expresses_quantities_in_a_system(ureg: UnitRegistry):
    cgs, si = ureg.system("CGS"), ureg.system("SI")
    assert cgs is not None and si is not None
    force = q(ureg, 2, "N").to_system(cgs)
    assert force.unit == ureg.parse("g*cm/s^2")
    assert force.is_close(q(ureg, 200_000, "g*cm/s^2"))
    road = System("road", units=[ureg.parse("km"), ureg.parse("h")])
    assert q(ureg, 10, "m/s").to_system(road).is_close(q(ureg, 36, "km/h"))


def test_expresses_quantities_in_preferred_units(ureg: UnitRegistry):
    si = ureg.system("SI")
    assert si is not None
    assert q(ureg, 3, "kg*m^2/s^2").to_preferred(si) == q(ureg, 3, "J")
    torque = q(ureg, 3, "N*m/rad")
    assert torque.to_preferred(si) == torque


def test_systems_leave_readings_unchanged(ureg: UnitRegistry):
    cgs = ureg.system("CGS")
    assert cgs is not None
    reading = q(ureg, 20, "°C")
    assert reading.to_system(cgs) == reading
    assert reading.to_preferred(cgs) == reading


def test_reexports_the_lower_packages():
    import inchworm_dimensions
    import inchworm_quantities
    import inchworm_units

    assert inchworm_quantities.Unit is inchworm_units.Unit
    assert inchworm_quantities.Dimension is inchworm_dimensions.Dimension
    assert inchworm_quantities.CompatPolicy is inchworm_dimensions.CompatPolicy
    assert inchworm_quantities.System is inchworm_units.System
    assert inchworm_quantities.Scale is inchworm_units.Scale


def test_types_report_the_public_package():
    assert Quantity.__module__ == "inchworm_quantities"
    assert QuantityError.__module__ == "inchworm_quantities"
    assert QuantityError.__name__ == "QuantityError"
    assert issubclass(QuantityError, ValueError)


def test_copies_as_itself(ureg: UnitRegistry):
    distance = q(ureg, 5, "km")
    assert copy.copy(distance) is distance
    assert copy.deepcopy(distance) is distance
    assert copy.deepcopy({"distance": distance})["distance"] is distance


def test_unit_names_resolve_in_the_default_registry():
    default = get_default_registry()
    assert get_default_registry() is default
    assert default.get("m") is not None  # a standard registry until set
    assert Quantity(2, "km") == Quantity(2, default.parse("km"))
    assert Quantity(2, "km").to("m") == Quantity(2000, "m")
    assert Quantity.parse("9.81 m/s^2") == Quantity(9.81, "m/s^2")
    with pytest.raises(UnitError, match="unknown unit"):
        Quantity(2, "furlongs_per_fortnight")


@pytest.mark.usefixtures("restore_default_registry")
def test_the_default_registry_can_be_replaced(ureg: UnitRegistry):
    custom = UnitRegistry.standard()
    set_default_registry(custom)
    assert get_default_registry() is custom
    assert Quantity(2, "m").unit == custom.parse("m")
    # A name resolves in the default registry, not in the other operand's.
    with pytest.raises(UnitError, match="cannot mix units"):
        q(ureg, 2, "km").to("m")


class Container:
    """A stand-in for a type that holds quantities, such as a pandas Series: neither a number nor
    an array, it handles operations with other types itself."""

    def answer(self, other: object) -> str:
        return "handled by the container"

    __add__ = __sub__ = __mul__ = __truediv__ = answer
    __radd__ = __rsub__ = __rmul__ = __rtruediv__ = answer
    __eq__ = __ne__ = answer  # type: ignore[assignment]


@pytest.mark.parametrize(
    "operation",
    [operator.add, operator.sub, operator.mul, operator.truediv, operator.eq, operator.ne],
)
def test_operations_with_other_types_are_left_to_them(operation: Callable[[Any, Any], Any]):
    assert operation(Quantity(2, "m"), Container()) == "handled by the container"
    assert operation(Container(), Quantity(2, "m")) == "handled by the container"


def test_an_object_with_its_own_equality_is_asked():
    assert Quantity(2, "m") == unittest.mock.ANY
    assert (Quantity(2, "m") != unittest.mock.ANY) is False


def test_other_objects_are_magnitudes_only_when_given_explicitly():
    day = datetime.timedelta(days=1)
    with pytest.raises(TypeError, match="unsupported operand"):
        Quantity(2, "m") * day
    assert Quantity(day, "1").magnitude is day
