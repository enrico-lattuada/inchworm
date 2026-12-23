"""Quantities in pandas: a column holds its magnitudes in one unit, which its dtype names, as in
`inchworm[m]`.

Importing this module registers the dtype with pandas.
"""

import re
from typing import Self

import numpy as np
from pandas.api.extensions import ExtensionDtype, register_extension_dtype

from inchworm_quantities import Quantity
from inchworm_units import Unit, get_default_registry

_DTYPE_NAME = re.compile(r"inchworm\[(.*)\]")


@register_extension_dtype
class QuantityDtype(ExtensionDtype):
    """The dtype of a column of quantities in `unit`: a `Unit`, or the text of one, read in the
    default registry. pandas also takes it by name: `inchworm[m]`."""

    type = Quantity
    # What a missing element of a column reads as.
    na_value = np.nan
    # The attributes that pandas compares and hashes a dtype by.
    _metadata = ("unit",)

    def __init__(self, unit: Unit | str) -> None:
        ureg = get_default_registry()
        self._unit = ureg.parse(unit) if isinstance(unit, str) else unit

    @property
    def unit(self) -> Unit:
        """The unit of every quantity in the column."""
        return self._unit

    @property
    def name(self) -> str:  # type: ignore[override]
        """The name pandas knows the dtype by, such as `inchworm[m]`."""
        return f"inchworm[{self.unit}]"

    def __repr__(self) -> str:
        return f"{type(self).__name__}('{self.unit}')"

    @classmethod
    def construct_from_string(cls, string: str) -> Self:
        """The dtype that `string` names. `TypeError` if it names another kind of dtype, which
        tells pandas to try the next one, and `UnitError` if the unit is unknown."""
        if not isinstance(string, str):
            raise TypeError(f"'construct_from_string' expects a string, got {type(string)}")
        match = _DTYPE_NAME.fullmatch(string)
        if match is None:
            raise TypeError(f"Cannot construct a '{cls.__name__}' from '{string}'")
        return cls(match[1])
