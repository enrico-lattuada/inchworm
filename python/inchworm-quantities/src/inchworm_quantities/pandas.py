"""Quantities in pandas: a column holds its magnitudes in one unit, which its dtype names, as in
`inchworm[m]`.

A quantity needs a dtype to become a column: `pd.Series(q, dtype="inchworm[m]")`. To multiply a
column of plain numbers by a quantity, first give it a unit: `numbers.astype("inchworm[1]") * q`.

Importing this module registers the dtype with pandas, and gives its columns of quantities the
methods of `QuantityAccessor`, as in `lengths.inchworm.to("km")`.
"""

import builtins
import math
import operator
import re
from collections.abc import Callable, Iterable, Iterator, Sequence
from fractions import Fraction
from numbers import Number, Real
from typing import Any, Literal, Self, TypeAlias, cast, overload

import numpy as np
import numpy.typing as npt
import pandas as pd
from pandas.api.extensions import (
    ExtensionArray,
    ExtensionDtype,
    no_default,
    register_extension_dtype,
    register_series_accessor,
    take,
)
from pandas.api.indexers import check_array_indexer
from pandas.api.types import is_numeric_dtype
from pandas.api.typing.aliases import DtypeObj, ScalarIndexer, SequenceIndexer, TakeIndexer

from inchworm_quantities import CompatPolicy, Quantity, QuantityError
from inchworm_units import Unit, UnitError, get_default_registry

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

    def _get_common_dtype(self, dtypes: list[DtypeObj]) -> Self | None:
        """This dtype, if columns of all `dtypes` can join one of this dtype: they combine in the
        unit of the first one. `None` otherwise, and pandas combines them in a column of objects."""
        for dtype in dtypes:
            if not isinstance(dtype, QuantityDtype):
                return None
            try:
                _join(Quantity(0.0, dtype.unit), self.unit)
            except ValueError:
                return None
        return self


def _element(quantity: Quantity) -> Quantity | float:
    """What an element of a column reads as: `quantity`, or `nan` if it is missing."""
    return QuantityDtype.na_value if math.isnan(quantity.magnitude) else quantity


def _is_missing(scalar: object) -> bool:
    """True for `None`, pd.NA, and any NaN."""
    return scalar is None or scalar is pd.NA or (isinstance(scalar, Real) and math.isnan(scalar))


_UNIT_RULES: dict[str, Callable[[Any], Any]] = {
    "min": np.min,
    "max": np.max,
    "mean": np.mean,
    "median": np.median,
    "sum": np.sum,
    "std": np.std,
    "sem": np.std,
    "var": np.var,
    "cummin": np.min,
    "cummax": np.max,
    "cumsum": np.cumsum,
}
"""For each method of a column that gives one quantity or a running one, NumPy's function with the
same rule for the unit of the result."""


def _join(quantity: Quantity, unit: Unit) -> Quantity:
    """`quantity` in `unit`, to join other quantities in it. Unlike `to`, it does not mix readings
    and differences: `to` makes a difference of 3 delta_degC a reading of -270.15°C."""
    if quantity.unit == unit:
        return quantity
    # NumPy's functions on quantities follow this rule, and give the unit of the first choice.
    # Its stubs do not know that they take quantities, hence `Any`.
    choices: list[Any] = [Quantity(0.0, unit), quantity]
    return cast(Quantity, np.where(False, *choices))


def _equal_magnitudes(value: object, unit: Unit) -> npt.NDArray[np.float64]:
    """The magnitudes that quantities in `unit` equal to `value` have: none if it does not compare
    with them, and NaN if it is missing."""
    if _is_missing(value):
        return np.array([math.nan])
    if isinstance(value, (float, int, Real)):
        value = Quantity(value, "1")
    if not isinstance(value, Quantity):
        return np.array([])
    try:
        magnitudes: npt.NDArray[np.float64] = np.atleast_1d(_join(value, unit).magnitude)
        return magnitudes
    except (QuantityError, UnitError):
        return np.array([])


def _magnitude(scalar: object, unit: Unit, *, stated: bool) -> float:
    """The magnitude of `scalar` in `unit`, or NaN if it is missing. If the unit is `stated`, by a
    dtype, a plain number is taken in it, and a quantity is converted as with `to`. Otherwise a
    number is refused, and a quantity has to join others in `unit`."""
    if isinstance(scalar, Quantity):
        return float((scalar.to(unit) if stated else _join(scalar, unit)).magnitude)
    # `float` and `int` are `Real` too, but checking them first is much faster.
    if stated and isinstance(scalar, (float, int, Real)):
        return float(scalar)
    if _is_missing(scalar):
        return math.nan
    raise TypeError(f"a column of quantities takes quantities, not {scalar!r}: give it a unit")


def _gather(scalars: Iterable[object], unit: Unit | None) -> Quantity:
    """One quantity holding all `scalars` in `unit`, or in the unit of the first quantity if `unit`
    is `None`, with NaN for missing values."""
    scalars = list(scalars)
    stated = unit is not None
    if unit is None:
        unit = next((scalar.unit for scalar in scalars if isinstance(scalar, Quantity)), None)
        if unit is None:
            raise TypeError("cannot tell the unit of the column: give a dtype, such as inchworm[m]")
    magnitudes = [_magnitude(scalar, unit, stated=stated) for scalar in scalars]
    return Quantity(np.array(magnitudes, dtype=float), unit)


_Addend: TypeAlias = Quantity | float | None
"""What a column can add or subtract, besides another column."""
_Factor: TypeAlias = _Addend | Unit | ExtensionArray | npt.NDArray[Any] | np.number[Any]
"""What a column can multiply or divide by, besides another column."""
_Exponent: TypeAlias = (
    Quantity | float | Fraction | ExtensionArray | npt.NDArray[Any] | np.number[Any]
)
"""What a column can be raised to, and what can be raised to a column."""
_Comparand: TypeAlias = _Addend | ExtensionArray | npt.NDArray[Any] | np.number[Any]
"""What a column can be ordered against."""

_LABELLED = (pd.Series, pd.Index, pd.DataFrame)
"""What pandas unpacks by itself, to call the operators and functions of the arrays inside."""


def _operand(operand: object, length: int) -> object:
    """`operand`, as an operator or function on a column of `length` rows takes it: one quantity for
    a whole column, and an array of floats for a column of numbers."""
    if isinstance(operand, QuantityArray):
        operand = operand.quantity
    elif isinstance(operand, (ExtensionArray, np.ndarray)):
        if not is_numeric_dtype(operand.dtype):
            raise TypeError(
                "a column of quantities combines with quantities and numbers, not with a column of "
                f"dtype {operand.dtype}"
            )
        if isinstance(operand, ExtensionArray):
            operand = operand.to_numpy(dtype=float, na_value=math.nan)
    # NumPy would repeat a single row.
    if isinstance(operand, (Quantity, np.ndarray)) and operand.ndim > 0 and len(operand) != length:
        raise ValueError(f"cannot combine columns of {length} and {len(operand)} rows")
    return math.nan if _is_missing(operand) else operand


def _column(result: object) -> object:
    """What a NumPy function on columns returns for `result`: a column for a quantity with one
    axis."""
    if not isinstance(result, Quantity):
        return result
    return _element(result) if result.ndim == 0 else QuantityArray(result)


class QuantityArray(ExtensionArray):
    """The values of a column of quantities: a float magnitude for each row, all in one unit. A
    missing value is stored as NaN, and reads as `nan`."""

    _magnitudes: npt.NDArray[np.float64]
    _unit: Unit
    # pandas' flag for an array that must not change.
    _readonly: bool

    def __init__(self, quantity: Quantity, *, copy: bool = False) -> None:
        magnitudes = np.asarray(quantity.magnitude)
        # NumPy would drop the imaginary part of a complex number, and the unit of a timedelta.
        if magnitudes.dtype.kind not in "biufO":
            raise TypeError(f"a column of quantities takes real magnitudes, not {magnitudes.dtype}")
        self._magnitudes = np.array(magnitudes, dtype=float, copy=copy or None)
        self._unit = quantity.unit
        self._readonly = not self._magnitudes.flags.writeable
        if self._magnitudes.ndim != 1:
            raise ValueError(f"a column takes one axis of magnitudes, not {self._magnitudes.ndim}")

    @classmethod
    def _from_sequence(
        cls, scalars: Iterable[object], *, dtype: QuantityDtype | None = None, copy: bool = False
    ) -> Self:
        """The array pandas builds from `scalars`, in the unit of `dtype`, or in that of the first
        quantity if there is no `dtype`."""
        unit = None if dtype is None else dtype.unit
        if isinstance(scalars, QuantityArray):
            scalars = scalars.quantity
        if isinstance(scalars, Quantity):
            return cls(scalars if unit is None else scalars.to(unit), copy=copy)
        # Plain numbers are in the unit of the dtype. This is the fast path for whole arrays.
        if unit is not None and isinstance(scalars, np.ndarray) and scalars.dtype.kind in "iuf":
            return cls(Quantity(scalars, unit), copy=copy)
        return cls(_gather(scalars, unit))

    @classmethod
    def _from_scalars(cls, scalars: Iterable[object], *, dtype: QuantityDtype) -> Self:
        """The array pandas builds from results, such as those of `Series.map`, if they can join a
        column of `dtype`. If it raises, as for plain numbers, pandas picks another dtype."""
        magnitudes = [_magnitude(scalar, dtype.unit, stated=False) for scalar in scalars]
        return cls(Quantity(np.array(magnitudes, dtype=float), dtype.unit))

    @property
    def quantity(self) -> Quantity:
        """The whole column as one quantity, with NaN for missing values. It shares the magnitudes
        of the column, which can be changed through it unless the column is read-only."""
        magnitudes = self._magnitudes
        if self._readonly:
            magnitudes = magnitudes.view()
            magnitudes.flags.writeable = False
        return Quantity(magnitudes, self._unit)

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

    def _joined(self, value: object) -> float | list[float] | npt.NDArray[np.float64]:
        """The magnitudes of `value` in the unit of the column: a quantity, a missing value, or
        several of them. A plain number is refused, since it does not say its unit."""
        if isinstance(value, QuantityArray):
            value = value.quantity
        if isinstance(value, Quantity):
            magnitudes: float | npt.NDArray[np.float64] = _join(value, self._unit).magnitude
            return magnitudes
        if isinstance(value, Iterable) and not isinstance(value, str):
            return [_magnitude(scalar, self._unit, stated=False) for scalar in value]
        return _magnitude(value, self._unit, stated=False)

    def __setitem__(self, key: ScalarIndexer | SequenceIndexer, value: object, /) -> None:
        """Stores `value` in the unit of the column: a quantity, a missing value, or several of
        them. A plain number is refused, since it does not say its unit."""
        if self._readonly:
            raise ValueError("Cannot modify read-only array")
        self._magnitudes[check_array_indexer(self, key)] = self._joined(value)

    def __iter__(self) -> Iterator[Quantity | float]:
        return map(_element, self.quantity)

    def __add__(self, other: Self | _Addend, /) -> Self:
        return self._operate(operator.add, self, self._addend(other))

    def __radd__(self, other: Self | _Addend, /) -> Self:
        return self._operate(operator.add, self._addend(other), self)

    def __sub__(self, other: Self | _Addend, /) -> Self:
        return self._operate(operator.sub, self, self._addend(other))

    def __rsub__(self, other: Self | _Addend, /) -> Self:
        return self._operate(operator.sub, self._addend(other), self)

    def __mul__(self, other: _Factor, /) -> Self:
        return self._operate(operator.mul, self, other)

    def __rmul__(self, other: _Factor, /) -> Self:
        return self._operate(operator.mul, other, self)

    def __truediv__(self, other: _Factor, /) -> Self:
        return self._operate(operator.truediv, self, other)

    def __rtruediv__(self, other: _Factor, /) -> Self:
        return self._operate(operator.truediv, other, self)

    def __pow__(self, exponent: _Exponent, /) -> Self:
        return self._operate(operator.pow, self, exponent)

    def __rpow__(self, base: _Exponent, /) -> Self:
        return self._operate(operator.pow, base, self)

    def __neg__(self) -> Self:
        return self._operate(operator.neg, self)

    def __pos__(self) -> Self:
        return self._operate(operator.pos, self)

    def __abs__(self) -> Self:
        return self._operate(operator.abs, self)

    def _addend(self, other: object) -> object:
        """`other`, to add or subtract. A missing value has no unit, so it takes the column's."""
        return Quantity(math.nan, self._unit) if _is_missing(other) else other

    def _operate(self, operation: Callable[..., Any], *operands: object) -> Self:
        """The column of the results of `operation` on whole columns at once."""
        if any(isinstance(operand, _LABELLED) for operand in operands):
            return NotImplemented  # type: ignore[no-any-return] # tells Python to ask `operand`
        result = operation(*[_operand(operand, len(self)) for operand in operands])
        # Multiplying by a unit gives a quantity that shares its magnitudes.
        shared = np.may_share_memory(result.magnitude, self._magnitudes)
        return type(self)(result, copy=shared)

    def _compare(self, comparison: np.ufunc, other: object) -> npt.NDArray[np.bool]:
        """The result of `comparison` on whole columns at once, in physical terms. A missing value
        compares as NaN."""
        if isinstance(other, _LABELLED):
            return NotImplemented  # type: ignore[no-any-return] # tells Python to ask `other`
        operand: Any = _operand(self._addend(other), len(self))
        if not isinstance(operand, (Quantity, Number, np.ndarray)):
            raise TypeError(f"a column of quantities does not compare with {other!r}")
        quantity: Any = self.quantity
        results: npt.NDArray[np.bool] = comparison(quantity, operand)
        return results

    def __lt__(self, other: _Comparand, /) -> npt.NDArray[np.bool]:
        return self._compare(np.less, other)

    def __le__(self, other: _Comparand, /) -> npt.NDArray[np.bool]:
        return self._compare(np.less_equal, other)

    def __gt__(self, other: _Comparand, /) -> npt.NDArray[np.bool]:
        return self._compare(np.greater, other)

    def __ge__(self, other: _Comparand, /) -> npt.NDArray[np.bool]:
        return self._compare(np.greater_equal, other)

    def __eq__(self, other: object, /) -> npt.NDArray[np.bool]:  # type: ignore[override]
        """Whether each quantity is physically equal to `other`: `1 km` is equal to `1000 m`, unlike
        with `==` on two quantities. `False` for what does not compare, such as another kind."""
        try:
            return self._compare(np.equal, other)
        except (QuantityError, UnitError, TypeError):
            # These may hold quantities that are equal.
            if isinstance(other, list) or getattr(other, "dtype", None) == object:
                raise
            return np.zeros(len(self), dtype=np.bool)

    def __ne__(self, other: object, /) -> npt.NDArray[np.bool]:  # type: ignore[override]
        equal = self.__eq__(other)
        return equal if equal is NotImplemented else ~equal

    def __array_ufunc__(self, ufunc: np.ufunc, method: str, *inputs: Any, **kwargs: Any) -> Any:
        """NumPy's function on whole columns at once, by its rules for quantities."""
        # A column can also be somewhere else, such as in `out`, which quantities don't support.
        if any(isinstance(value, _LABELLED) for value in inputs) or not any(
            value is self for value in inputs
        ):
            return NotImplemented
        result = getattr(ufunc, method)(*[_operand(value, len(self)) for value in inputs], **kwargs)
        return tuple(map(_column, result)) if isinstance(result, tuple) else _column(result)

    def isna(self) -> npt.NDArray[np.bool]:
        return np.isnan(self._magnitudes)

    def copy(self) -> Self:
        return type(self)(self.quantity, copy=True)

    def take(
        self, indexer: TakeIndexer, *, allow_fill: bool = False, fill_value: object = None
    ) -> Self:
        """The elements at the positions `indexer`. With `allow_fill`, the position -1 gives
        `fill_value`, or a missing value without one."""
        fill = _magnitude(fill_value, self._unit, stated=False)
        taken = take(self._magnitudes, indexer, allow_fill=allow_fill, fill_value=fill)
        return type(self)(Quantity(cast("npt.NDArray[np.float64]", taken), self._unit))

    # pandas would build a column from the given value alone, with the dtype of this one, and so
    # accept a plain number. Reading the value back from `_from_scalars` applies the rules first.
    def insert(self, loc: int, item: object) -> Self:
        """This array with `item` inserted before the position `loc`."""
        value = self._from_scalars([item], dtype=self.dtype)[0]
        inserted: Self = super().insert(loc, value)  # type: ignore[misc] # not in the stubs
        return inserted

    def shift(self, periods: int = 1, fill_value: object = None) -> Self:
        """The elements moved by `periods` positions, with `fill_value` in the freed ones."""
        value = self._from_scalars([fill_value], dtype=self.dtype)[0]
        return super().shift(periods, value)

    def _values_for_factorize(self) -> tuple[npt.NDArray[np.float64], float]:
        # Magnitudes in one unit are equal, and in order, when the quantities are. So pandas finds and
        # sorts the values of a column by them.
        return self._magnitudes, QuantityDtype.na_value

    @classmethod
    def _from_factorized(cls, values: npt.NDArray[np.float64], original: Self) -> Self:
        return original._with_magnitudes(values)

    def _values_for_argsort(self) -> npt.NDArray[np.float64]:
        return self._magnitudes

    def _with_magnitudes(self, magnitudes: npt.NDArray[np.floating]) -> Self:
        """A column of `magnitudes` in the unit of this one."""
        return type(self)(Quantity(magnitudes, self._unit))

    def unique(self) -> Self:
        """The different quantities in the order they first appear. All missing values count as
        one."""
        return self._with_magnitudes(pd.unique(self._magnitudes))

    def duplicated(self, keep: Literal["first", "last", False] = "first") -> npt.NDArray[np.bool]:
        """Whether each quantity appears more than once, except in the row to `keep`."""
        return pd.Series(self._magnitudes).duplicated(keep).to_numpy()

    def value_counts(self, dropna: bool = True) -> "pd.Series[int]":
        """How many times each quantity appears, with the quantities as the index."""
        counts = pd.Series(self._magnitudes).value_counts(sort=False, dropna=dropna)
        counts.index = pd.Index(self._with_magnitudes(counts.index.to_numpy()))
        return counts

    def _mode(self, dropna: bool = True) -> Self:
        return self._with_magnitudes(pd.Series(self._magnitudes).mode(dropna).to_numpy())

    def isin(self, values: Iterable[object]) -> npt.NDArray[np.bool]:
        """Whether each quantity is equal to one of `values`, as with `==`. A missing value is, if
        one of them is missing too."""
        if isinstance(values, QuantityArray):
            values = [values.quantity]
        equal = [_equal_magnitudes(value, self._unit) for value in values]
        return pd.Series(self._magnitudes).isin(np.concatenate([[], *equal])).to_numpy()

    def searchsorted(  # type: ignore[override]  # pandas has one signature per kind of value.
        self,
        value: object,
        side: Literal["left", "right"] = "left",
        sorter: npt.NDArray[np.intp] | None = None,
    ) -> npt.NDArray[np.intp] | np.intp:
        """The positions where `value`, one quantity or several, keeps the column in order."""
        return np.searchsorted(self._magnitudes, self._joined(value), side=side, sorter=sorter)

    def _result_unit(self, name: str) -> Unit:
        """The unit of what the method `name` gives for this column."""
        rule = _UNIT_RULES[name]
        unit: Unit = rule(Quantity(np.zeros(1), self._unit)).unit
        return unit

    def _reduce(
        self, name: str, *, skipna: bool = True, keepdims: bool = False, **kwargs: Any
    ) -> Any:
        """What the method `name` of a column gives, such as `sum`."""
        if name not in _UNIT_RULES:
            return super()._reduce(name, skipna=skipna, keepdims=keepdims, **kwargs)
        unit = self._result_unit(name)
        magnitude = getattr(pd.Series(self._magnitudes), name)(skipna=skipna, **kwargs)
        reduced = type(self)(Quantity(np.array([magnitude], dtype=float), unit))
        return reduced if keepdims else reduced[0]

    def _accumulate(
        self,
        name: Literal["cummin", "cummax", "cumsum", "cumprod"],
        *,
        skipna: bool = True,
        **kwargs: Any,
    ) -> Self:
        """What the method `name` of a column gives, such as `cumsum`: a result for each row."""
        if name not in _UNIT_RULES:
            return super()._accumulate(name, skipna=skipna, **kwargs)
        unit = self._result_unit(name)
        magnitudes = getattr(pd.Series(self._magnitudes), name)(skipna=skipna, **kwargs)
        return type(self)(Quantity(magnitudes.to_numpy(), unit))

    def _quantile(
        self,
        qs: npt.NDArray[np.float64],
        interpolation: Literal["linear", "lower", "higher", "midpoint", "nearest"],
    ) -> Self:
        """The quantiles `qs` of the column, in its unit."""
        quantiles = pd.Series(self._magnitudes).quantile(qs, interpolation)
        return self._with_magnitudes(quantiles.to_numpy())

    def _numbers(self) -> Any:
        """The magnitudes as an array of floats of pandas, which computes on all groups at once.
        `Any`, since the stubs do not have its methods."""
        return pd.arrays.FloatingArray(values=self._magnitudes, mask=self.isna())

    def _groupby_quantile(self, **kwargs: Any) -> Self:
        quantiles = self._numbers()._groupby_quantile(**kwargs)
        return self._with_magnitudes(quantiles.to_numpy(dtype=float, na_value=math.nan))

    def _groupby_op(self, *, how: str, **kwargs: Any) -> Any:
        """What the method `how` of a groupby gives, such as `sum`: a result for each group, or for
        each row."""
        if how in ("idxmin", "idxmax"):
            return self._numbers()._groupby_op(how=how, **kwargs)
        if how == "rank":
            ranks = self._numbers()._groupby_op(how=how, **kwargs)
            return ranks.to_numpy(dtype=float, na_value=math.nan)
        if how not in _UNIT_RULES:
            return super()._groupby_op(how=how, **kwargs)  # type: ignore[misc] # not in the stubs
        unit = self._result_unit(how)
        results = self._numbers()._groupby_op(how=how, **kwargs)
        return type(self)(Quantity(results.to_numpy(dtype=float, na_value=math.nan), unit))

    @classmethod
    def _concat_same_type(cls, to_concat: Sequence[Self]) -> Self:
        """The rows of all arrays in one. pandas has converted them to one dtype before."""
        quantities: list[Any] = [array.quantity for array in to_concat]
        return cls(cast(Quantity, np.concatenate(quantities)))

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

    def to_numpy(
        self, dtype: npt.DTypeLike | None = None, copy: bool = False, na_value: object = no_default
    ) -> npt.NDArray[np.object_]:
        """The quantities one by one, in an array of objects, with `na_value`, if given, for the
        missing ones. The array is always new, whatever `copy` says."""
        elements = self.__array__(dtype)
        if na_value is not no_default:
            elements[self.isna()] = na_value
        return elements


@register_series_accessor("inchworm")
class QuantityAccessor:
    """What a Series of quantities has besides the methods of pandas, as `series.inchworm`."""

    def __init__(self, column: "pd.Series[Any]") -> None:
        array = column.array
        if not isinstance(array, QuantityArray):
            # pandas expects this error, which makes `hasattr` false.
            raise AttributeError(  # noqa: TRY004
                f"only a column of quantities has `.inchworm`, not one of dtype {column.dtype}"
            )
        self._column = column
        self._quantity = array.quantity

    @property
    def unit(self) -> Unit:
        """The unit of every quantity in the column."""
        return self._quantity.unit

    @property
    def magnitude(self) -> "pd.Series[float]":
        """The magnitudes as a column of floats, with NaN for missing values."""
        return self._like_column(self._quantity.magnitude)

    def to(self, unit: Unit | str, *, policy: CompatPolicy | None = None) -> "pd.Series[Any]":
        """The column in `unit`, converted as `Quantity.to` does."""
        return self._like_column(QuantityArray(self._quantity.to(unit, policy=policy)))

    def _like_column(self, values: Any) -> "pd.Series[Any]":
        """A copy of `values` with the labels and the name of the column."""
        return pd.Series(values, index=self._column.index, name=self._column.name, copy=True)
