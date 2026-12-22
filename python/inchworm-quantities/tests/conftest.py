from collections.abc import Iterator

import pytest

from inchworm_units import get_default_registry, set_default_registry


@pytest.fixture
def restore_default_registry() -> Iterator[None]:
    """Restores the default registry after a test that sets it: it is process-wide."""
    previous = get_default_registry()
    yield
    set_default_registry(previous)
