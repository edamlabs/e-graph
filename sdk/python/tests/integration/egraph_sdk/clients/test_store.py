"""The SDK's store client over the native binding's oracle: a graph in, the SDK's models out."""

import egraph as binding

from egraph_sdk.clients.store import StoreClient
from egraph_sdk.models.graph import Edge, Graph, Node

GRAPH = Graph(
    schema="graph/0.1",
    nodes=(Node(id="a", label="Module", name="a"), Node(id="b", label="Module", name="b")),
    edges=(Edge(from_="a", to="b", label="imports"),),
)


async def test_store_round_trips_the_sdk_graph_through_the_binding() -> None:
    store = StoreClient(binding.reference())
    await store.ingest(GRAPH)
    answers = (
        await store.lookup("a"),
        await store.neighbours("a"),
        await store.path("b", "a"),
        await store.subgraph("a"),
    )
    assert answers == (GRAPH.nodes[0], frozenset({"b"}), None, GRAPH)


async def test_store_over_ladybug_answers_as_over_the_oracle() -> None:
    oracle, ladybug = StoreClient(binding.reference()), StoreClient(await binding.cypher("ladybug", scope="sdk"))
    await oracle.ingest(GRAPH)
    await ladybug.ingest(GRAPH)
    assert await ladybug.subgraph("b", 1, "in") == await oracle.subgraph("b", 1, "in")
