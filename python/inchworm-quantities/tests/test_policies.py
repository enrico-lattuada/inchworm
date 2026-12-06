"""Compatibility policies: global, scoped with `allow`, and explicit with `policy=`."""

import asyncio
from collections.abc import Generator

import pytest

from inchworm_quantities import (
    CompatPolicy,
    CompatRule,
    Quantity,
    Unit,
    UnitError,
    UnitRegistry,
    allow,
    global_policy,
    set_global_policy,
)


@pytest.fixture(scope="module")
def ureg() -> UnitRegistry:
    return UnitRegistry.standard()


@pytest.fixture(scope="module")
def spin(ureg: UnitRegistry) -> CompatRule:
    """Permits angular velocity (`rad/s`) and frequency (`1/s`)."""
    return CompatRule.pair(ureg.dims.parse("angular_velocity"), ureg.dims.parse("frequency"))


@pytest.fixture
def restore_global_policy() -> Generator[None]:
    previous = global_policy()
    yield
    set_global_policy(previous)


def rad_per_s(ureg: UnitRegistry, magnitude: float) -> Quantity:
    return Quantity(magnitude, ureg.parse("rad/s"))


def per_s(ureg: UnitRegistry) -> Unit:
    return ureg.parse("1/s")


def test_strict_by_default(ureg: UnitRegistry):
    assert global_policy().rules == []
    with pytest.raises(UnitError, match="partially compatible"):
        rad_per_s(ureg, 2).to(per_s(ureg))


def test_the_global_policy_applies_everywhere(
    ureg: UnitRegistry, spin: CompatRule, restore_global_policy: None
):
    previous = set_global_policy(CompatPolicy(spin))
    assert previous.rules == []
    assert len(global_policy().rules) == 1
    assert rad_per_s(ureg, 2).to(per_s(ureg)) == Quantity(2, per_s(ureg))


def test_allow_permits_until_the_block_ends(ureg: UnitRegistry, spin: CompatRule):
    with allow(spin):
        assert rad_per_s(ureg, 2).to(per_s(ureg)) == Quantity(2, per_s(ureg))
        with allow(CompatPolicy(CompatRule.all_partial())):
            assert rad_per_s(ureg, 2).to(per_s(ureg)) == Quantity(2, per_s(ureg))
        assert rad_per_s(ureg, 2).to(per_s(ureg)) == Quantity(2, per_s(ureg))
    with pytest.raises(UnitError):
        rad_per_s(ureg, 2).to(per_s(ureg))


def test_nested_scopes_add_their_rules(ureg: UnitRegistry, spin: CompatRule):
    torque = CompatRule.pair(ureg.dims.parse("torque"), ureg.dims.parse("energy"))
    n_m_per_rad = Quantity(3, ureg.parse("N*m/rad"))
    with allow(spin), allow(torque):
        assert rad_per_s(ureg, 2).to(per_s(ureg)) == Quantity(2, per_s(ureg))
        assert n_m_per_rad.to(ureg.parse("J")) == Quantity(3, ureg.parse("J"))


def test_a_scope_ends_on_an_exception(ureg: UnitRegistry, spin: CompatRule):
    with pytest.raises(RuntimeError), allow(spin):
        raise RuntimeError
    with pytest.raises(UnitError):
        rad_per_s(ureg, 2).to(per_s(ureg))


def test_addition_and_subtraction_use_the_effective_policy(ureg: UnitRegistry, spin: CompatRule):
    a, b = rad_per_s(ureg, 3), Quantity(1, per_s(ureg))
    with pytest.raises(UnitError):
        a + b
    with allow(spin):
        assert a + b == rad_per_s(ureg, 4)
        assert a - b == rad_per_s(ureg, 2)


def test_an_explicit_policy_replaces_the_ambient_one(ureg: UnitRegistry, spin: CompatRule):
    a, b = rad_per_s(ureg, 3), Quantity(1, per_s(ureg))
    permissive, strict = CompatPolicy(spin), CompatPolicy()
    assert a.to(per_s(ureg), policy=permissive) == Quantity(3, per_s(ureg))
    assert a.add(b, policy=permissive) == rad_per_s(ureg, 4)
    assert a.sub(b, policy=permissive) == rad_per_s(ureg, 2)
    with allow(spin):
        with pytest.raises(UnitError):
            a.to(per_s(ureg), policy=strict)
        with pytest.raises(UnitError):
            a.add(b, policy=strict)


def test_allow_decorates_functions(ureg: UnitRegistry, spin: CompatRule):
    @allow(spin)
    def convert() -> Quantity:
        return rad_per_s(ureg, 2).to(per_s(ureg))

    assert convert() == Quantity(2, per_s(ureg))
    assert convert() == Quantity(2, per_s(ureg))
    with pytest.raises(UnitError):
        rad_per_s(ureg, 2).to(per_s(ureg))


def test_a_scope_stays_in_its_asyncio_task(ureg: UnitRegistry, spin: CompatRule):
    async def main() -> Quantity:
        entered, checked = asyncio.Event(), asyncio.Event()

        async def inside() -> Quantity:
            with allow(spin):
                entered.set()
                await checked.wait()
                return rad_per_s(ureg, 2).to(per_s(ureg))

        async def outside() -> None:
            await entered.wait()
            try:
                with pytest.raises(UnitError):
                    rad_per_s(ureg, 2).to(per_s(ureg))
            finally:
                checked.set()

        converted, _ = await asyncio.gather(inside(), outside())
        return converted

    assert asyncio.run(main()) == Quantity(2, per_s(ureg))


def test_functions_report_the_public_package():
    for function in [allow, global_policy, set_global_policy]:
        assert function.__module__ == "inchworm_quantities", function
