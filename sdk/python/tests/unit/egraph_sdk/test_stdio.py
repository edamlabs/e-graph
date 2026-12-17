import asyncio
import io
import json
import time
from typing import Annotated

import pytest

from egraph_sdk.annotator import NodeAnnotator
from egraph_sdk.models.input import NodeInput
from egraph_sdk.models.manifest import Namespace, Rollup
from egraph_sdk.stdio import StdioServer
from egraph_sdk.values import Values


class Chars(Values):
    chars: Annotated[int, Rollup.SUM]


class Pace:
    """What a slow annotator saw: how many calls were in flight at once, at most."""

    def __init__(self) -> None:
        self.now = self.most = 0


class SlowAnnotator(NodeAnnotator[Chars]):
    namespace = Namespace("acme.slow", version="1")
    concurrency = 4
    pace = Pace()

    async def run(self, node: NodeInput) -> Chars | None:
        self.pace.now += 1
        self.pace.most = max(self.pace.most, self.pace.now)
        await asyncio.sleep(0.1)
        self.pace.now -= 1
        return Chars(chars=len(node.node.name))


class FailingAnnotator(NodeAnnotator[Chars]):
    namespace = Namespace("acme.failing", version="1")

    async def run(self, node: NodeInput) -> Chars | None:
        await asyncio.sleep(0.05 if node.node.name == "first" else 0)
        raise ValueError(f"cannot read {node.node.name}")


def message(names: list[str], scope: str = "node") -> bytes:
    nodes = [
        {"node": {"id": f"id:{n}", "label": "L", "name": n}, "ancestors": [], "incoming": [], "outgoing": []}
        for n in names
    ]
    return json.dumps({"op": "run", "scope": scope, "inputs": nodes}).encode()


@pytest.fixture
def pace() -> Pace:
    SlowAnnotator.pace = Pace()
    return SlowAnnotator.pace


async def test_stdio_manifest_answers_the_derived_manifest() -> None:
    answer = json.loads(await StdioServer(SlowAnnotator()).answer(b'{"op": "manifest"}'))
    assert answer["scope"] == "node"
    assert answer["api_version"] == 1
    assert answer["namespace"]["name"] == "acme.slow"
    assert answer["namespace"]["rollup"] == {"chars": "sum"}
    assert answer["namespace"]["provenance"] == "egraph-sdk:acme.slow@1"


async def test_stdio_run_answers_patches_in_input_order() -> None:
    answer = json.loads(await StdioServer(SlowAnnotator()).answer(message(["a", "bb", "ccc"])))
    assert answer == {
        "patches": [
            {"target": "id:a", "key": "chars", "value": 1},
            {"target": "id:bb", "key": "chars", "value": 2},
            {"target": "id:ccc", "key": "chars", "value": 3},
        ]
    }


async def test_stdio_batch_runs_concurrently_not_in_turn(pace: Pace) -> None:
    names = [f"n{i}" for i in range(20)]
    started = time.perf_counter()
    answer = json.loads(await StdioServer(SlowAnnotator()).answer(message(names)))
    elapsed = time.perf_counter() - started
    assert len(answer["patches"]) == 20
    assert elapsed < 20 * 0.1 / 3, f"{elapsed:.2f}s: a sequential run takes 2.0s, a run bounded by 4 takes 0.5s"
    assert pace.most > 1


async def test_stdio_batch_is_bounded_by_the_semaphore(pace: Pace) -> None:
    await StdioServer(SlowAnnotator()).answer(message([f"n{i}" for i in range(12)]))
    assert pace.most == SlowAnnotator.concurrency


async def test_stdio_failure_is_the_first_inputs_error_whatever_the_timing() -> None:
    answer = json.loads(await StdioServer(FailingAnnotator()).answer(message(["first", "second"])))
    assert answer == {"error": "ValueError: cannot read first"}


@pytest.mark.parametrize(
    ("line", "why"),
    [
        (b"not json", "unreadable"),
        (b'{"op": "dance"}', "unreadable"),
        (message(["a"], scope="graph"), "scope"),
        (b'{"op": "run", "scope": "node", "inputs": [{"node": 1}]}', "inputs"),
    ],
    ids=["not-json", "unknown-op", "other-scope", "input-not-one"],
)
async def test_stdio_unservable_message_is_an_error_not_a_crash(line: bytes, why: str) -> None:
    answer = json.loads(await StdioServer(SlowAnnotator()).answer(line))
    assert set(answer) == {"error"}
    assert why in answer["error"]


async def test_stdio_loop_answers_one_line_per_message_until_input_closes() -> None:
    source = io.BytesIO(b'{"op": "manifest"}\nnot json\n' + message(["ab"]) + b"\n")
    sink = io.BytesIO()
    await StdioServer(SlowAnnotator()).run(source, sink)
    answers = [json.loads(line) for line in sink.getvalue().splitlines()]
    assert [next(iter(a)) for a in answers] == ["namespace", "error", "patches"]
    assert answers[2]["patches"][0]["value"] == 2
