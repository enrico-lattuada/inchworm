from collections.abc import Iterator

import pytest

from inchworm_dimensions import DimensionRegistry
from inchworm_units import UnitRegistry, get_default_registry, set_default_registry


@pytest.fixture
def restore_default_registry() -> Iterator[None]:
    """Restores the default registry after a test that sets it: it is process-wide."""
    previous = get_default_registry()
    yield
    set_default_registry(previous)


@pytest.fixture
def heights() -> UnitRegistry:
    """Meter, foot and second, with three scales: `altitude` in m, `above_airfield` in ft with
    its zero at 250 on `altitude`, and `road_position` in m, related to neither."""
    dims = DimensionRegistry("heights")
    length, time = dims.add_base("length"), dims.add_base("time")
    ureg = UnitRegistry("heights", dims)
    m = ureg.add_base("meter", "m", length)
    ureg.add_base("second", "s", time)
    ft = ureg.add_derived("foot", "ft", m, factor=0.3048)
    altitude = ureg.add_scale("altitude", "alt", m, aliases=["elevation"])
    ureg.add_scale("above_airfield", "aal", ft, reference=altitude, zero=250.0)
    ureg.add_scale("road_position", "pos", m)
    return ureg


@pytest.fixture
def heights_by_default(heights: UnitRegistry, restore_default_registry: None) -> UnitRegistry:
    """`heights` as the default registry, for the duration of a test."""
    set_default_registry(heights)
    return heights
