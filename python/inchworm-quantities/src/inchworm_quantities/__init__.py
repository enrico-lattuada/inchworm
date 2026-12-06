"""Quantities with units: 5 km, 20 °C."""

from importlib.metadata import version

from inchworm_core import __version__ as _core_version
from inchworm_core.quantities import Quantity, QuantityError
from inchworm_dimensions import Dimension, DimensionError, DimensionRegistry
from inchworm_units import Converter, Unit, UnitError, UnitRegistry

__version__ = version("inchworm-quantities")

if __version__ != _core_version:
    raise ImportError(
        f"inchworm-quantities {__version__} requires inchworm-core {__version__}, found {_core_version}"
    )

__all__ = [
    "Converter",
    "Dimension",
    "DimensionError",
    "DimensionRegistry",
    "Quantity",
    "QuantityError",
    "Unit",
    "UnitError",
    "UnitRegistry",
]
