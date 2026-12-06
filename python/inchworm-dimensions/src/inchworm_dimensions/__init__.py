"""Physical dimensions with named kinds."""

from importlib.metadata import version

from inchworm_core import __version__ as _core_version
from inchworm_core.dimensions import (
    CompatPolicy,
    CompatRule,
    Dimension,
    DimensionError,
    DimensionRegistry,
)

__version__ = version("inchworm-dimensions")

if __version__ != _core_version:
    raise ImportError(
        f"inchworm-dimensions {__version__} requires inchworm-core {__version__}, found {_core_version}"
    )

__all__ = ["CompatPolicy", "CompatRule", "Dimension", "DimensionError", "DimensionRegistry"]
