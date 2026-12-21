"""The binding over the Neo4j and Memgraph test servers (`make drivers-up`): the oracle's answers, and the login."""

import json

import pytest

import egraph

pytestmark = pytest.mark.live

SERVERS = ("neo4j", "memgraph")


@pytest.fixture(params=SERVERS)
async def server(request: pytest.FixtureRequest, typed: bytes) -> egraph.Driver:
    """A test server holding the typed graph under scope `binding`."""
    driver = await egraph.cypher(request.param, scope="binding")
    await driver.ingest(typed)
    return driver


async def test_a_server_answers_as_the_oracle(server: egraph.Driver, oracle: egraph.Driver) -> None:
    questions = (
        lambda d: d.neighbours("m2", "in"),
        lambda d: d.neighbours("f1", "both", "calls"),
        lambda d: d.pattern("Module", "imports", "Module"),
        lambda d: d.lookup("a/ü.rs"),
    )
    for ask in questions:
        found, expected = await ask(server), await ask(oracle)
        assert (json.loads(found) if isinstance(found, str) else found) == (
            json.loads(expected) if isinstance(expected, str) else expected
        )
    assert json.loads(await server.subgraph("m1", 2)) == json.loads(await oracle.subgraph("m1", 2))


async def test_the_test_login_given_explicitly_opens_the_server() -> None:
    driver = await egraph.cypher("neo4j", "127.0.0.1:45790", scope="binding", user="neo4j", password="egraphbench1")
    assert driver.engine == "neo4j"


async def test_a_wrong_password_is_refused_by_the_server() -> None:
    with pytest.raises(egraph.DriverError):
        await egraph.cypher("neo4j", "127.0.0.1:45790", scope="binding", user="neo4j", password="wrong")
