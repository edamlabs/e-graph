import pytest
from fakedoor import FakeDoor

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.errors import DoorError
from egraph_sdk.export import subgraph, to_rustworkx
from egraph_sdk.models.door import Span

SPAN = {"uri": "a.rs", "start": 0, "end": 6, "text": "fn f()"}
CUT = {
    "node": "a",
    "nodes": [
        {"id": "a", "label": "File", "name": "a.rs"},
        {"id": "f", "label": "Function", "name": "f", "parent": "a"},
        {"id": "g", "label": "Function", "name": "g", "parent": "a"},
    ],
    "edges": [{"from": "f", "to": "g", "label": "calls", "weight": 2.0}],
}


@pytest.fixture
def served(door: FakeDoor) -> FakeDoor:
    door.answers["/slice"] = (200, CUT)
    door.answers["/annotations"] = (200, {"node": "a", "layers": {"f": {"acme": {"k": 1}}}})
    door.answers["/content"] = (200, {"node": "a", "content": {"f": SPAN, "g": {"uri": "a.rs", "state": "stale"}}})
    return door


async def test_subgraph_without_content_never_asks_for_it(served: FakeDoor) -> None:
    graph = await subgraph(DoorClient(served.url), "a", ns=["acme"])
    assert sorted(served.asked) == ["/annotations?node=a&depth=subtree&ns=acme", "/slice?node=a&depth=subtree"]
    assert (len(graph.nodes), len(graph.edges), graph.contents) == (3, 1, {})
    assert graph.layers == {"f": {"acme": {"k": 1}}}


async def test_subgraph_with_content_carries_what_the_door_read(served: FakeDoor) -> None:
    graph = await subgraph(DoorClient(served.url), "a", content=True)
    assert graph.contents["f"] == Span(uri="a.rs", start=0, end=6, text="fn f()")
    assert set(graph.contents) == {"f", "g"}


async def test_subgraph_content_too_large_comes_through_a_job(served: FakeDoor) -> None:
    served.sequences["/content"] = [
        (413, {"code": "too-large", "message": "9 nodes"}),
        (
            202,
            {
                "job": "c1",
                "status": {
                    "id": "c1",
                    "namespace": "egraph.content",
                    "state": "queued",
                    "progress": 0,
                    "created_ms": 1,
                },
            },
        ),
    ]
    served.answers["/jobs/c1"] = (
        200,
        {"id": "c1", "namespace": "egraph.content", "state": "done", "progress": 1, "created_ms": 1},
    )
    served.answers["/jobs/c1/result"] = (200, {"node": "a", "content": {"f": SPAN}})
    graph = await subgraph(DoorClient(served.url), "a", content=True)
    assert set(graph.contents) == {"f"}


async def test_subgraph_refusal_is_the_doors(door: FakeDoor) -> None:
    door.answers["/slice"] = (404, {"code": "unknown-node", "message": "no node"})
    door.answers["/annotations"] = (404, {"code": "unknown-node", "message": "no node"})
    with pytest.raises(DoorError) as refusal:
        await subgraph(DoorClient(door.url), "ghost")
    assert refusal.value.code == "unknown-node"


async def test_to_rustworkx_has_the_slices_nodes_and_edges_with_their_payloads(served: FakeDoor) -> None:
    graph = to_rustworkx(await subgraph(DoorClient(served.url), "a", content=True))
    assert (graph.num_nodes(), graph.num_edges()) == (3, 1)
    payloads = {payload["id"]: payload for payload in graph.nodes()}
    assert payloads["f"] == {
        "id": "f",
        "label": "Function",
        "name": "f",
        "layers": {"acme": {"k": 1}},
        "content": "fn f()",
    }
    assert (payloads["g"]["content"], payloads["a"]["layers"]) == (None, {})
    [(source, target, edge)] = graph.weighted_edge_list()
    assert (graph[source]["id"], graph[target]["id"], edge) == ("f", "g", {"label": "calls", "weight": 2.0})
