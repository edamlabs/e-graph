"""The binding over a user's own SPARQL endpoint: a Fuseki the driver starts stands for it, reached by URL alone."""

import json
from collections.abc import AsyncIterator

import pytest

import egraph

pytestmark = pytest.mark.live

BASE = "http://127.0.0.1:45703/ds"


@pytest.fixture
async def endpoint(typed: bytes) -> AsyncIterator[egraph.Driver]:
    """The typed graph under scope `endpoint`, written and read through the endpoint while the server lives."""
    server = await egraph.sparql("fuseki", scope="endpoint")
    driver = await egraph.endpoint(f"{BASE}/sparql", f"{BASE}/data", scope="endpoint")
    await driver.ingest(typed)
    yield driver
    del server


async def test_an_endpoint_answers_as_the_oracle(endpoint: egraph.Driver, oracle: egraph.Driver) -> None:
    assert endpoint.engine == "remote"
    questions = (
        lambda d: d.neighbours("m2", "in"),
        lambda d: d.neighbours("f1", "both", "calls"),
        lambda d: d.pattern("Module", "imports", "Module"),
        lambda d: d.lookup("a/ü.rs"),
    )
    for ask in questions:
        found, expected = await ask(endpoint), await ask(oracle)
        assert (json.loads(found) if isinstance(found, str) else found) == (
            json.loads(expected) if isinstance(expected, str) else expected
        )
    assert json.loads(await endpoint.subgraph("m1", 2)) == json.loads(await oracle.subgraph("m1", 2))
