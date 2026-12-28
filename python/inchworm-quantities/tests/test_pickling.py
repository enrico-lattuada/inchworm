"""Pickling quantities, units, scales and values on scales, which are unpickled in the default
registry."""

import pickle
from collections.abc import Callable
from fractions import Fraction

import numpy as np
import pytest

from inchworm_quantities import (
    DimensionRegistry,
    Quantity,
    ScaleValue,
    UnitError,
    UnitRegistry,
    get_default_registry,
    set_default_registry,
)

pytestmark = pytest.mark.usefixtures("restore_default_registry")

# `Quantity(2, "km")` as pickled by the first version that could: pickles on disk must stay readable.
STORED = (
    b"\x80\x02cinchworm_quantities\nQuantity\nq\x00G@\x00\x00\x00\x00\x00\x00\x00"
    b"cinchworm_units\n_unpickle_unit\nq\x01X\x02\x00\x00\x00kmq\x02X\x08\x00\x00\x00standardq\x03"
    b"X\x01\x00\x00\x001q\x04\x86q\x05\x86q\x06Rq\x07\x86q\x08Rq\t."
)

# `ScaleValue(1000, "aal")` of the registry `heights`, as pickled by the first version that could.
STORED_SCALE_VALUE = (
    b"\x80\x02cinchworm_quantities\nScaleValue\nq\x00G@\x8f@\x00\x00\x00\x00\x00"
    b"cinchworm_units\n_unpickle_scale\nq\x01X\x0e\x00\x00\x00above_airfieldq\x02"
    b"X\x07\x00\x00\x00heightsq\x03X\x01\x00\x00\x000q\x04\x86q\x05\x86q\x06Rq\x07\x86q\x08Rq\t."
)


@pytest.mark.parametrize(
    "magnitude",
    [1.5, Fraction(1, 3), np.float32(2), np.arange(3.0)],
    ids=["float", "Fraction", "float32", "array"],
)
@pytest.mark.parametrize("unit", ["km/h", "degC", "N*m/rad", "m^2", "1"])
def test_quantities_survive_pickling(magnitude: float, unit: str):
    quantity = Quantity(magnitude, unit)
    loaded = pickle.loads(pickle.dumps(quantity))
    assert loaded.unit == quantity.unit
    assert type(loaded.magnitude) is type(quantity.magnitude)
    np.testing.assert_array_equal(loaded.magnitude, quantity.magnitude)


def test_units_are_unpickled_in_the_default_registry():
    data = pickle.dumps(get_default_registry().parse("km"))
    receiver = UnitRegistry.standard()  # as in another process: same name, other units
    set_default_registry(receiver)
    assert pickle.loads(data) == receiver.parse("km")


def test_stored_pickles_stay_readable():
    assert pickle.loads(STORED) == Quantity(2, "km")


def test_unpickling_needs_a_registry_of_the_same_name():
    data = pickle.dumps(Quantity(2, "m"))
    number = pickle.dumps(Quantity(1, "m") / Quantity(2, "m"))
    dims = DimensionRegistry.standard()
    plant = UnitRegistry("plant", dims)
    plant.add_base("meter", "m", dims.parse("length"))  # the same text, in another registry
    set_default_registry(plant)
    with pytest.raises(UnitError, match="with registry `standard` .* default registry is `plant`"):
        pickle.loads(data)
    assert pickle.loads(number).magnitude == 0.5  # `1` belongs to no registry


def test_unpickling_a_missing_unit_names_the_registry_versions():
    data = pickle.dumps(Quantity(2, "mi"))
    receiver = UnitRegistry.standard()
    receiver.remove("mile")
    set_default_registry(receiver)
    with pytest.raises(UnitError, match=r"unknown unit `mi`.*pickled with .*\(version 1\)"):
        pickle.loads(data)


def test_a_unit_that_would_not_read_back_is_not_pickled():
    with pytest.raises(UnitError, match="set_default_registry"):
        pickle.dumps(Quantity(2, UnitRegistry.standard().parse("km")))  # of another registry
    registry = UnitRegistry.standard()
    set_default_registry(registry)
    mile = registry.parse("mi")
    registry.remove("mile")
    registry.add_derived("mile", "mi", "1852 m")
    with pytest.raises(UnitError, match="does not read `mi` as this unit"):
        pickle.dumps(mile)


@pytest.mark.parametrize("name", ["altitude", "above_airfield", "road_position"])
def test_scales_survive_pickling(heights_by_default: UnitRegistry, name: str):
    scale = heights_by_default.parse_scale(name)
    assert pickle.loads(pickle.dumps(scale)) == scale


def test_a_scale_is_pickled_by_its_name_and_its_registry(heights_by_default: UnitRegistry):
    # By its name, not its symbol `aal` or an alias: the name is what the registry files it under.
    state = heights_by_default.parse_scale("aal").__reduce__()[1]
    assert state == ("above_airfield", ("heights", "0"))


@pytest.mark.parametrize(
    "magnitude",
    [1.5, Fraction(1, 3), np.float32(2), np.arange(3.0)],
    ids=["float", "Fraction", "float32", "array"],
)
@pytest.mark.parametrize("scale", ["alt", "aal"])
def test_values_on_scales_survive_pickling(
    heights_by_default: UnitRegistry, magnitude: float, scale: str
):
    value = ScaleValue(magnitude, scale)
    loaded = pickle.loads(pickle.dumps(value))
    assert loaded.scale == value.scale
    assert type(loaded.magnitude) is type(value.magnitude)
    np.testing.assert_array_equal(loaded.magnitude, value.magnitude)


def test_scales_are_unpickled_in_the_default_registry(
    heights_by_default: UnitRegistry, make_heights: Callable[..., UnitRegistry]
):
    sent = heights_by_default.parse_scale("aal")
    data = pickle.dumps(sent)
    receiver = make_heights()  # as in another process: same name, other scales
    set_default_registry(receiver)
    loaded = pickle.loads(data)
    assert loaded == receiver.parse_scale("aal")
    assert loaded != sent


def test_stored_pickles_of_values_on_scales_stay_readable(heights_by_default: UnitRegistry):
    loaded = pickle.loads(STORED_SCALE_VALUE)
    assert isinstance(loaded, ScaleValue)
    assert loaded.magnitude == 1000.0
    assert loaded.scale == heights_by_default.parse_scale("aal")


def test_unpickling_a_scale_needs_a_registry_of_the_same_name(
    heights_by_default: UnitRegistry, make_heights: Callable[..., UnitRegistry]
):
    data = pickle.dumps(ScaleValue(1000, "aal"))
    set_default_registry(make_heights("plant"))  # the same scales, in a registry of another name
    with pytest.raises(UnitError, match="with registry `heights` .* default registry is `plant`"):
        pickle.loads(data)


def test_unpickling_a_missing_scale_names_the_registry_versions(
    heights_by_default: UnitRegistry, make_heights: Callable[..., UnitRegistry]
):
    data = pickle.dumps(ScaleValue(1000, "aal"))
    receiver = make_heights()
    receiver.remove_scale("above_airfield")
    set_default_registry(receiver)
    with pytest.raises(
        UnitError, match=r"unknown scale `above_airfield`.*pickled with .*\(version 0\)"
    ):
        pickle.loads(data)


def test_a_scale_that_would_not_read_back_is_not_pickled(
    heights_by_default: UnitRegistry, make_heights: Callable[..., UnitRegistry]
):
    elsewhere = make_heights().parse_scale("aal")  # of another registry
    with pytest.raises(UnitError, match="set_default_registry"):
        pickle.dumps(elsewhere)
    with pytest.raises(UnitError, match="set_default_registry"):
        pickle.dumps(ScaleValue(1000, elsewhere))
    position = heights_by_default.parse_scale("pos")
    heights_by_default.remove_scale("road_position")
    heights_by_default.add_scale("road_position", "pos", heights_by_default.parse("m"))
    with pytest.raises(UnitError, match="does not read `road_position` as this scale"):
        pickle.dumps(position)
