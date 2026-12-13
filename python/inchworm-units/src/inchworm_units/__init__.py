"""Units with exact conversions."""

from importlib.metadata import version

from inchworm_core import __version__ as _core_version
from inchworm_core.units import (
    Converter,
    System,
    Unit,
    UnitError,
    UnitRegistry,
    get_default_registry,
    set_default_registry,
)

__version__ = version("inchworm-units")

if __version__ != _core_version:
    raise ImportError(
        f"inchworm-units {__version__} requires inchworm-core {__version__}, found {_core_version}"
    )

__all__ = [
    "Converter",
    "System",
    "Unit",
    "UnitError",
    "UnitRegistry",
    "get_default_registry",
    "set_default_registry",
]
