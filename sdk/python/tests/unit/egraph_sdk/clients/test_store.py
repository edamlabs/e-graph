import json

import msgspec
import pytest
from beartype.roar import BeartypeCallHintParamViolation
from fakedriver import FakeDriver

from egraph_sdk.clients.ports import DriverPort
from egraph_sdk.clients.store import StoreClient
from egraph_sdk.models.graph import Edge, Graph, Node

GRAPH = Graph(
    schema="graph/0.1",
    nodes=(Node(id="a", label="Module", name="a"), Node(id="b", label="Module", name="b")),
    edges=(Edge(from_="a", to="b", label="imports"),),
)


def test_store_fake_meets_the_port() -> None:
    assert isinstance(FakeDriver(), DriverPort)


def test_store_refuses_what_is_no_driver() -> None:
    with pytest.raises(BeartypeCallHintParamViolation):
        StoreClient(object())  # ty: ignore[invalid-argument-type]


async def test_store_ingest_sends_the_graph_as_its_contract_json() -> None:
    fake = FakeDriver()
    await StoreClient(fake).ingest(GRAPH)
    sent = json.loads(fake.ingested[0])
    assert (sent["schema"], [n["id"] for n in sent["nodes"]], sent["edges"][0]["from"]) == (
        "graph/0.1",
        ["a", "b"],
        "a",
    )


async def test_store_lookup_types_the_node_and_none_stays_none() -> None:
    found = await StoreClient(FakeDriver(node='{"id": "a", "label": "Module", "name": "a"}')).lookup("a")
    assert (found, await StoreClient(FakeDriver()).lookup("z")) == (Node(id="a", label="Module", name="a"), None)


async def test_store_subgraph_types_the_graph() -> None:
    fake = FakeDriver(graph=msgspec.json.encode(GRAPH).decode())
    assert await StoreClient(fake).subgraph("a", 2, "out") == GRAPH
    assert fake.asked == [("subgraph", "a", 2, "out")]


async def test_store_passes_the_scalar_questions_through() -> None:
    fake = FakeDriver()
    store = StoreClient(fake)
    answers = (
        await store.neighbours("a", "in", "imports"),
        await store.pattern("Module", "imports", "Module", "b"),
        await store.path("a", "b"),
        store.engine,
    )
    assert answers == (frozenset({"b"}), frozenset({("a", "b")}), ["a", "b"], "fake")
    assert fake.asked == [
        ("neighbours", "a", "in", "imports"),
        ("pattern", "Module", "imports", "Module", "b"),
        ("path", "a", "b"),
    ]
