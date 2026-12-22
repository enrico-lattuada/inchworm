"""Pickling quantities and units, which are unpickled in the default registry."""

import pickle
from fractions import Fraction

import numpy as np
import pytest

from inchworm_quantities import (
    DimensionRegistry,
    Quantity,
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
