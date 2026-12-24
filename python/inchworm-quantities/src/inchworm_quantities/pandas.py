"""Quantities in pandas: a column holds its magnitudes in one unit, which its dtype names, as in
`inchworm[m]`.

Importing this module registers the dtype with pandas.
"""

import builtins
import math
import re
from collections.abc import Callable, Iterable, Iterator
from numbers import Real
from typing import Self, overload

import numpy as np
import numpy.typing as npt
import pandas as pd
from pandas.api.extensions import ExtensionArray, ExtensionDtype, register_extension_dtype
from pandas.api.indexers import check_array_indexer
from pandas.api.typing.aliases import ScalarIndexer, SequenceIndexer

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

    @classmethod
    def construct_array_type(cls) -> "builtins.type[QuantityArray]":
        """The class of the arrays that pandas stores columns of this dtype in."""
        return QuantityArray


def _element(quantity: Quantity) -> Quantity | float:
    """What an element of a column reads as: `quantity`, or `nan` if it is missing."""
    return QuantityDtype.na_value if math.isnan(quantity.magnitude) else quantity


def _is_missing(scalar: object) -> bool:
    """True for `None`, pd.NA, and any NaN."""
    return scalar is None or scalar is pd.NA or (isinstance(scalar, Real) and math.isnan(scalar))


def _magnitude(scalar: object, unit: Unit, *, numbers: bool) -> float:
    """The magnitude of `scalar` in `unit`, or NaN if it is missing. With `numbers`, a plain number
    is taken in `unit`; otherwise it is refused."""
    if isinstance(scalar, Quantity):
        return float(scalar.to(unit).magnitude)
    # `float` and `int` are `Real` too, but checking them first is much faster.
    if numbers and isinstance(scalar, (float, int, Real)):
        return float(scalar)
    if _is_missing(scalar):
        return math.nan
    raise TypeError(f"a column of quantities takes quantities, not {scalar!r}: give it a unit")


def _gather(scalars: Iterable[object], unit: Unit | None, *, numbers: bool) -> Quantity:
    """One quantity holding all `scalars` in `unit`, or in the unit of the first quantity if `unit`
    is `None`, with NaN for missing values. With `numbers`, plain numbers are taken in `unit`;
    otherwise they are refused."""
    scalars = list(scalars)
    if unit is None:
        unit = next((scalar.unit for scalar in scalars if isinstance(scalar, Quantity)), None)
        if unit is None:
            raise TypeError("cannot tell the unit of the column: give a dtype, such as inchworm[m]")
    magnitudes = [_magnitude(scalar, unit, numbers=numbers) for scalar in scalars]
    return Quantity(np.array(magnitudes, dtype=float), unit)


class QuantityArray(ExtensionArray):
    """The values of a column of quantities: a float magnitude for each row, all in one unit. A
    missing value is stored as NaN, and reads as `nan`."""

    _magnitudes: npt.NDArray[np.float64]
    _unit: Unit

    def __init__(self, quantity: Quantity, *, copy: bool = False) -> None:
        self._magnitudes = np.array(quantity.magnitude, dtype=float, copy=copy or None)
        self._unit = quantity.unit
        if self._magnitudes.ndim != 1:
            raise ValueError(f"a column takes one axis of magnitudes, not {self._magnitudes.ndim}")

    @classmethod
    def _from_sequence(
        cls, scalars: Iterable[object], *, dtype: QuantityDtype | None = None, copy: bool = False
    ) -> Self:
        """The array pandas builds from `scalars`, in the unit of `dtype`, or in that of the first
        quantity if there is no `dtype`."""
        unit = None if dtype is None else dtype.unit
        if isinstance(scalars, Quantity):
            return cls(scalars if unit is None else scalars.to(unit), copy=copy)
        # Plain numbers are in the unit of the dtype. This is the fast path for whole arrays.
        if unit is not None and isinstance(scalars, np.ndarray) and scalars.dtype.kind in "iuf":
            return cls(Quantity(scalars, unit), copy=copy)
        return cls(_gather(scalars, unit, numbers=unit is not None))

    @property
    def quantity(self) -> Quantity:
        """The whole column as one quantity, with NaN for missing values. It shares the magnitudes
        of the column."""
        return Quantity(self._magnitudes, self._unit)

    @property
    def dtype(self) -> QuantityDtype:
        return QuantityDtype(self._unit)

    @property
    def nbytes(self) -> int:
        return self._magnitudes.nbytes

    def __len__(self) -> int:
        return len(self._magnitudes)

    @overload
    def __getitem__(self, key: ScalarIndexer, /) -> Quantity | float: ...
    @overload
    def __getitem__(self, key: SequenceIndexer, /) -> Self: ...
    def __getitem__(self, key: ScalarIndexer | SequenceIndexer, /) -> Quantity | float | Self:
        selected = self.quantity[check_array_indexer(self, key)]
        return _element(selected) if selected.ndim == 0 else type(self)(selected)

    def __iter__(self) -> Iterator[Quantity | float]:
        return map(_element, self.quantity)

    def isna(self) -> npt.NDArray[np.bool]:
        return np.isnan(self._magnitudes)

    def copy(self) -> Self:
        return type(self)(self.quantity, copy=True)

    def _formatter(self, boxed: bool = False) -> Callable[[object], str]:
        return str

    def __array__(
        self, dtype: npt.DTypeLike | None = None, copy: bool | None = None
    ) -> npt.NDArray[np.object_]:
        """The quantities one by one, in an array of objects. Not their magnitudes, which would
        drop the unit: those are `quantity.magnitude`."""
        if dtype is not None and np.dtype(dtype) != object:
            raise TypeError(
                f"a column of quantities does not convert to {np.dtype(dtype)}, which would drop "
                "its unit"
            )
        if copy is False:
            raise ValueError("a column of quantities converts to an array only by copying")
        elements = np.fromiter(self.quantity, dtype=object, count=len(self))
        elements[self.isna()] = QuantityDtype.na_value
        return elements
