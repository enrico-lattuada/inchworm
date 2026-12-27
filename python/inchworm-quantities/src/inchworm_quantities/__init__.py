"""Quantities with units: 5 km, 20 °C."""

from collections.abc import Generator
from contextlib import contextmanager
from importlib.metadata import version

from inchworm_core import __version__ as _core_version
from inchworm_core.quantities import (
    Quantity,
    QuantityError,
    ScaleValue,
    _scope_policy,
    global_policy,
    set_global_policy,
)
from inchworm_dimensions import (
    CompatPolicy,
    CompatRule,
    Dimension,
    DimensionError,
    DimensionRegistry,
)
from inchworm_units import (
    Converter,
    Scale,
    System,
    Unit,
    UnitError,
    UnitRegistry,
    get_default_registry,
    set_default_registry,
)

__version__ = version("inchworm-quantities")

if __version__ != _core_version:
    raise ImportError(
        f"inchworm-quantities {__version__} requires inchworm-core {__version__}, found {_core_version}"
    )

__all__ = [
    "CompatPolicy",
    "CompatRule",
    "Converter",
    "Dimension",
    "DimensionError",
    "DimensionRegistry",
    "Quantity",
    "QuantityError",
    "Scale",
    "ScaleValue",
    "System",
    "Unit",
    "UnitError",
    "UnitRegistry",
    "allow",
    "get_default_registry",
    "global_policy",
    "set_default_registry",
    "set_global_policy",
]


@contextmanager
def allow(policy: CompatPolicy | CompatRule) -> Generator[None]:
    """Permits `policy`'s rules in the current context, in addition to the global policy and any
    enclosing scope, until the block ends. Each asyncio task sees only its own scopes, and a new
    thread starts with none. Also usable as a decorator.
    """
    policy = CompatPolicy(policy) if isinstance(policy, CompatRule) else policy
    outer = _scope_policy.get()
    outer_rules = outer.rules if outer is not None else []
    token = _scope_policy.set(CompatPolicy(*outer_rules, *policy.rules))
    try:
        yield
    finally:
        _scope_policy.reset(token)
