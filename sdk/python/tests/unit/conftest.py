from collections.abc import Iterator

import pytest
from fakedoor import FakeDoor


@pytest.fixture
def door() -> Iterator[FakeDoor]:
    fake = FakeDoor()
    fake.thread.start()
    yield fake
    fake.close()
