"""The binding's drivers answer the five questions as the oracle does, and refuse what the contract refuses."""

import asyncio
import json
import socket
import time
from collections.abc import Callable

import pytest

import egraph

IDS = ("m1", "m2", "a/ü.rs", "b.rs", "f1", "f2", "d1", "absent")
LABELS = ("Module", "File", "Function", "data-class")
KINDS = ("imports", "calls", "defined in")
DIRECTIONS = ("out", "in", "both")


def subgraph(text: str) -> tuple[list[dict], list[dict]]:
    """A subgraph's nodes and edges, as dicts: what two stores must agree on."""
    graph = json.loads(text)
    return graph["nodes"], graph["edges"]


async def test_the_oracle_answers_the_fixture_as_written(oracle: egraph.Driver) -> None:
    answers = (
        await oracle.neighbours("m2", "in"),
        await oracle.neighbours("f1", "out", "defined in"),
        await oracle.pattern("Module", "imports", "Module"),
        await oracle.path("a/ü.rs", "m1"),
        await oracle.path("m1", "a/ü.rs"),
        json.loads(await oracle.lookup("d1") or "null")["label"],
    )
    assert answers == (
        frozenset({"m1", "a/ü.rs"}),
        frozenset({"d1"}),
        frozenset({("m1", "m2"), ("m2", "m1")}),
        ["a/ü.rs", "m2", "m1"],
        None,
        "data-class",
    )


async def test_lookup_answers_each_node_as_the_oracle(store: egraph.Driver, oracle: egraph.Driver) -> None:
    for id in IDS:
        found, expected = await store.lookup(id), await oracle.lookup(id)
        assert (found and json.loads(found)) == (expected and json.loads(expected)), id


async def test_neighbours_answer_every_direction_and_kind_as_the_oracle(
    store: egraph.Driver, oracle: egraph.Driver
) -> None:
    for id in IDS:
        for direction in DIRECTIONS:
            for kind in (None, *KINDS):
                expected = await oracle.neighbours(id, direction, kind)
                assert await store.neighbours(id, direction, kind) == expected, (id, direction, kind)


async def test_pattern_answers_every_label_pair_as_the_oracle(store: egraph.Driver, oracle: egraph.Driver) -> None:
    for source in LABELS:
        for kind in KINDS:
            for target in LABELS:
                expected = await oracle.pattern(source, kind, target)
                assert await store.pattern(source, kind, target) == expected, (source, kind, target)
    assert await store.pattern("Module", "imports", "Module", name="m2") == await oracle.pattern(
        "Module", "imports", "Module", name="m2"
    )


async def test_path_is_a_shortest_walk_when_the_oracle_has_one(store: egraph.Driver, oracle: egraph.Driver) -> None:
    for source in IDS:
        for target in IDS:
            found, expected = await store.path(source, target), await oracle.path(source, target)
            ends = None if found is None else (len(found), found[0], found[-1])
            assert ends == (None if expected is None else (len(expected), source, target)), (source, target)


async def test_subgraph_answers_every_reach_as_the_oracle(store: egraph.Driver, oracle: egraph.Driver) -> None:
    for id in IDS[:-1]:
        for hops in (1, 2, 3):
            for direction in DIRECTIONS:
                expected = subgraph(await oracle.subgraph(id, hops, direction))
                assert subgraph(await store.subgraph(id, hops, direction)) == expected, (id, hops, direction)


async def test_a_typed_ingest_without_a_scope_is_refused(typed: bytes) -> None:
    driver = await egraph.cypher("ladybug")
    with pytest.raises(egraph.DriverError, match="scope"):
        await driver.ingest(typed)


async def test_the_oracle_refuses_a_question_before_any_ingest() -> None:
    with pytest.raises(egraph.DriverError, match="ingest"):
        await egraph.reference().lookup("m1")


@pytest.mark.parametrize(
    ("call", "error"),
    [
        (lambda d: d.neighbours("m1", "sideways"), ValueError),
        (lambda d: d.subgraph("m1", 0), ValueError),
        (lambda d: d.subgraph("m1", 4), ValueError),
        (lambda d: d.ingest({"schema": "graph/0.1"}), TypeError),
    ],
)
def test_a_request_out_of_the_contract_is_refused_before_it_runs(
    call: Callable[[egraph.Driver], object], error: type[Exception]
) -> None:
    with pytest.raises(error):
        call(egraph.reference())


async def test_a_document_out_of_the_contract_is_a_value_error() -> None:
    with pytest.raises(ValueError, match="unknown field"):
        await egraph.reference().ingest(b'{"schema": "graph/0.1", "nodes": [], "edges": [], "extra": 1}')


@pytest.mark.parametrize(
    "open_",
    [
        lambda: egraph.cypher("arangodb"),  # ty: ignore[invalid-argument-type]
        lambda: egraph.cypher("ladybug", mode="wide"),  # ty: ignore[invalid-argument-type]
        lambda: egraph.cypher("ladybug", dialect="sql"),  # ty: ignore[invalid-argument-type]
        lambda: egraph.cypher("ladybug", scope="-x"),
        lambda: egraph.cypher("neo4j", user="neo4j"),
        lambda: egraph.sparql("virtuoso"),  # ty: ignore[invalid-argument-type]
        lambda: egraph.endpoint("http://127.0.0.1:1/sparql", "http://127.0.0.1:1/data", password="x"),
        lambda: egraph.endpoint("http://127.0.0.1:1/sparql", "http://127.0.0.1:1/data", scope="-x"),
    ],
)
def test_a_door_refuses_a_word_out_of_its_set(open_: Callable[[], object]) -> None:
    with pytest.raises(ValueError):  # noqa: PT011
        open_()


async def test_an_endpoint_nothing_answers_is_refused_at_open() -> None:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    with pytest.raises(egraph.DriverError, match="http"):
        await egraph.endpoint(f"http://127.0.0.1:{port}/sparql", f"http://127.0.0.1:{port}/data", scope="alpha")


async def test_the_event_loop_runs_while_a_store_ingests(typed: bytes) -> None:
    driver = await egraph.cypher("ladybug", scope="alpha")
    gaps: list[float] = []

    async def tick() -> None:
        last = time.perf_counter()
        for _ in range(50):
            await asyncio.sleep(0.001)
            gaps.append(time.perf_counter() - (last := time.perf_counter() if False else last))
            last = time.perf_counter()

    await asyncio.gather(tick(), *(driver.ingest(typed) for _ in range(5)))
    assert max(gaps) < 0.1


def test_relabel_renames_labels_and_names_the_keys_that_matched_nothing(typed: bytes) -> None:
    rules = json.dumps(
        {"schema": "relabel/0.1", "nodes": {"Module": "Unit", "Ghost": "X"}, "edges": {"calls": "invokes"}}
    )
    graph, nodes, edges = egraph.relabel(typed, rules)
    labels = {node["label"] for node in json.loads(graph)["nodes"]}
    assert ("Unit" in labels, "Module" in labels, nodes, edges) == (True, False, ["Ghost"], [])
