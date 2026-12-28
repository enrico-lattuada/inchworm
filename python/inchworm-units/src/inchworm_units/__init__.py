"""Units with exact conversions."""

from importlib.metadata import version

from inchworm_core import __version__ as _core_version
from inchworm_core.units import (
    Converter,
    Scale,
    System,
    Unit,
    UnitError,
    UnitRegistry,
    get_default_registry,
    set_default_registry,
)

# Not public, but pickled units and scales refer to it here.
from inchworm_core.units import _unpickle_scale as _unpickle_scale
from inchworm_core.units import _unpickle_unit as _unpickle_unit

__version__ = version("inchworm-units")

if __version__ != _core_version:
    raise ImportError(
        f"inchworm-units {__version__} requires inchworm-core {__version__}, found {_core_version}"
    )

__all__ = [
    "Converter",
    "Scale",
    "System",
    "Unit",
    "UnitError",
    "UnitRegistry",
    "get_default_registry",
    "set_default_registry",
]
