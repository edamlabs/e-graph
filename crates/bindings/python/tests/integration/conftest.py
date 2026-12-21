"""The typed driver fixture, ingested once into each store the binding opens without a server, beside the oracle."""

from pathlib import Path

import pytest

import egraph

TYPED = Path(__file__).resolve().parents[5] / "tests/resources/drivers/typed.json"


@pytest.fixture(scope="session")
def typed() -> bytes:
    """The `graph/0.1` document every driver test reads."""
    return TYPED.read_bytes()


@pytest.fixture
async def oracle(typed: bytes) -> egraph.Driver:
    """The reference, holding the typed graph."""
    driver = egraph.reference()
    await driver.ingest(typed)
    return driver


@pytest.fixture(params=["ladybug", "oxigraph"])
async def store(request: pytest.FixtureRequest, typed: bytes) -> egraph.Driver:
    """Each store with no server to start, holding the typed graph under scope `alpha`."""
    opened = (
        await egraph.cypher("ladybug", scope="alpha")
        if request.param == "ladybug"
        else await egraph.sparql("oxigraph", scope="alpha")
    )
    await opened.ingest(typed)
    return opened
