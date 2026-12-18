import asyncio

import pytest
from fakedoor import FakeDoor

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Depth, Gone, Span, Staleness
from egraph_sdk.models.job import JobState

DOCUMENT = {
    "schema": "annotation/0.1",
    "namespace": {"name": "acme.tally", "version": "1", "provenance": "acme:tally@1"},
    "nodes": {"n": {"size": 3}},
}


def status(state: str) -> dict[str, object]:
    return {"id": "j1", "namespace": "acme.tally", "state": state, "progress": 0.5, "created_ms": 1}


async def test_door_projection_is_the_json_it_serves(door: FakeDoor) -> None:
    door.answers["/projection"] = (200, {"units": [{"id": "u"}]})
    assert await DoorClient(door.url).projection() == {"units": [{"id": "u"}]}


async def test_door_annotations_asks_the_query_and_types_the_slice(door: FakeDoor) -> None:
    door.answers["/annotations"] = (
        200,
        {"node": "n:1", "layers": {"n:1": {"acme": {"k": 1}}}, "rollups": {"n:1": {"acme": {"k": 3}}}},
    )
    slice_ = await DoorClient(door.url).annotations("n:1", depth=Depth.SUBTREE, ns=["acme", "other"])
    assert door.asked == ["/annotations?node=n%3A1&depth=subtree&ns=acme,other"]
    assert slice_.layers == {"n:1": {"acme": {"k": 1}}}
    assert slice_.rollups["n:1"]["acme"]["k"] == 3


async def test_door_annotations_defaults_to_the_node_and_every_namespace(door: FakeDoor) -> None:
    door.answers["/annotations"] = (200, {"node": "a"})
    slice_ = await DoorClient(door.url).annotations("a")
    assert door.asked == ["/annotations?node=a&depth=node"]
    assert slice_.layers == {}


async def test_door_content_tells_text_from_what_is_gone(door: FakeDoor) -> None:
    door.answers["/content"] = (
        200,
        {
            "node": "f",
            "content": {
                "f": {"uri": "a.rs", "start": 0, "end": 5, "text": "fn f()"},
                "g": {"uri": "a.rs", "state": "stale"},
            },
        },
    )
    content = await DoorClient(door.url).content("f", depth=Depth.SUBTREE)
    assert door.asked == ["/content?node=f&depth=subtree"]
    assert content.content["f"] == Span(uri="a.rs", start=0, end=5, text="fn f()")
    assert content.content["g"] == Gone(uri="a.rs", state=Staleness.STALE)


async def test_door_load_says_what_a_subtree_weighs(door: FakeDoor) -> None:
    door.answers["/load"] = (200, {"nodes": 5, "levels": [1, 2, 2], "bytes": 40})
    load = await DoorClient(door.url).load("n", depth=Depth.SUBTREE)
    assert door.asked == ["/load?node=n&depth=subtree"]
    assert (load.nodes, load.levels, load.bytes) == (5, (1, 2, 2), 40)


async def test_door_cut_types_the_nodes_and_edges_of_a_slice(door: FakeDoor) -> None:
    door.answers["/slice"] = (
        200,
        {
            "node": "a",
            "nodes": [{"id": "a", "label": "C", "name": "a"}, {"id": "b", "label": "C", "name": "b", "parent": "a"}],
            "edges": [{"from": "a", "to": "b", "label": "uses", "weight": 2.0}],
        },
    )
    cut = await DoorClient(door.url).cut("a", depth=Depth.SUBTREE)
    assert door.asked == ["/slice?node=a&depth=subtree"]
    assert [n.id for n in cut.nodes] == ["a", "b"]
    assert (cut.edges[0].from_, cut.edges[0].weight) == ("a", 2.0)


async def test_door_annotate_inline_answers_the_document_without_a_job(door: FakeDoor) -> None:
    door.answers["/annotate"] = (200, DOCUMENT)
    document = await DoorClient(door.url).annotate("n", "acme.tally", depth=Depth.SUBTREE)
    assert (door.verbs, door.asked) == (["POST"], ["/annotate?node=n&depth=subtree&ns=acme.tally"])
    assert document.nodes == {"n": {"size": 3}}


async def test_door_annotate_too_large_goes_async_and_waits_for_the_same_document(door: FakeDoor) -> None:
    door.sequences["/annotate"] = [
        (413, {"code": "too-large", "message": "9 nodes"}),
        (202, {"job": "j1", "status": status("queued")}),
    ]
    door.sequences["/jobs/j1"] = [(200, status("running")), (200, status("done"))]
    door.answers["/jobs/j1/result"] = (200, DOCUMENT)
    document = await DoorClient(door.url).annotate("n", "acme.tally", depth=Depth.SUBTREE, wait=30)
    assert door.asked[:2] == [
        "/annotate?node=n&depth=subtree&ns=acme.tally",
        "/annotate?node=n&depth=subtree&ns=acme.tally&async=true",
    ]
    assert document.nodes == {"n": {"size": 3}}


async def test_door_annotate_without_waiting_is_a_job_at_once(door: FakeDoor) -> None:
    door.answers["/annotate"] = (202, {"job": "j1", "status": status("queued")})
    door.answers["/jobs/j1"] = (200, status("running"))
    job = await DoorClient(door.url).annotate("n", "acme.tally", wait=False)
    assert door.asked == ["/annotate?node=n&depth=node&ns=acme.tally&async=true"]
    assert (job.id, (await job.status()).state) == ("j1", JobState.RUNNING)


async def test_door_annotate_that_outlasts_its_wait_times_out(door: FakeDoor) -> None:
    door.answers["/annotate"] = (202, {"job": "j1", "status": status("queued")})
    door.answers["/jobs/j1"] = (200, status("running"))
    job = await DoorClient(door.url).annotate("n", "acme.tally", wait=False)
    with pytest.raises(TimeoutError):
        await job.wait(timeout=0.2, poll=0.01)


async def test_door_job_waits_to_done_and_reads_its_result(door: FakeDoor) -> None:
    door.answers["/annotate"] = (202, {"job": "j1", "status": status("queued")})
    door.sequences["/jobs/j1"] = [(200, status("queued")), (200, status("running")), (200, status("done"))]
    door.answers["/jobs/j1/result"] = (200, DOCUMENT)
    job = await DoorClient(door.url).annotate("n", "acme.tally", wait=False)
    ended = await job.wait(timeout=10, poll=0.01)
    assert ended.state is JobState.DONE
    assert (await job.result()).namespace.name == "acme.tally"


async def test_door_job_cancel_is_a_delete_and_answers_the_ending_status(door: FakeDoor) -> None:
    door.answers["/annotate"] = (202, {"job": "j1", "status": status("queued")})
    door.answers["/jobs/j1"] = (200, status("cancelled"))
    job = await DoorClient(door.url).annotate("n", "acme.tally", wait=False)
    assert (await job.cancel()).state is JobState.CANCELLED
    assert door.verbs[-1] == "DELETE"


@pytest.mark.parametrize(
    ("answer", "code", "status_"),
    [
        ((404, {"code": "no-jobs", "message": "no --jobs"}), "no-jobs", 404),
        ((404, {"code": "unknown-job", "message": "no job"}), "unknown-job", 404),
        ((409, {"code": "not-ready", "message": "running"}), "not-ready", 409),
    ],
    ids=["no-jobs", "unknown-job", "not-ready"],
)
async def test_door_job_refusals_are_typed_with_code_and_status(
    door: FakeDoor, answer: tuple[int, object], code: str, status_: int
) -> None:
    door.answers["/jobs/j1/result"] = answer
    door.answers["/jobs/j1"] = answer
    job = DoorClient(door.url).job("j1")
    for call in (job.result, job.status):
        with pytest.raises(DoorError) as refusal:
            await call()
        assert (refusal.value.code, refusal.value.status) == (code, status_)


async def test_door_annotate_too_large_without_jobs_is_the_no_jobs_refusal(door: FakeDoor) -> None:
    door.sequences["/annotate"] = [
        (413, {"code": "too-large", "message": "9 nodes"}),
        (404, {"code": "no-jobs", "message": "no --jobs"}),
    ]
    with pytest.raises(DoorError) as refusal:
        await DoorClient(door.url).annotate("n", "acme.tally")
    assert refusal.value.code == "no-jobs"


async def test_door_content_inline_is_the_text_and_async_is_a_job_for_it(door: FakeDoor) -> None:
    entry = {"uri": "a.rs", "start": 0, "end": 5, "text": "fn f()"}
    door.sequences["/content"] = [
        (200, {"node": "f", "content": {"f": entry}}),
        (202, {"job": "c1", "status": status("queued")}),
    ]
    door.answers["/jobs/c1"] = (200, status("done"))
    door.answers["/jobs/c1/result"] = (200, {"node": "f", "content": {"f": entry}})
    client = DoorClient(door.url)
    assert (await client.content("f")).content["f"] == Span(uri="a.rs", start=0, end=5, text="fn f()")
    job = await client.content("f", depth=Depth.SUBTREE, async_=True)
    assert door.asked[-1] == "/content?node=f&depth=subtree&async=true"
    assert (await job.result()).content["f"] == Span(uri="a.rs", start=0, end=5, text="fn f()")


async def test_door_content_too_large_is_refused_with_its_code(door: FakeDoor) -> None:
    door.answers["/content"] = (413, {"code": "too-large", "message": "9 nodes"})
    with pytest.raises(DoorError) as refusal:
        await DoorClient(door.url).content("f", depth=Depth.SUBTREE)
    assert (refusal.value.code, refusal.value.status) == ("too-large", 413)


async def test_door_refusal_carries_the_doors_code(door: FakeDoor) -> None:
    door.answers["/annotations"] = (404, {"code": "unknown-node", "message": "no node `x`"})
    with pytest.raises(DoorError, match="unknown-node") as refusal:
        await DoorClient(door.url).annotations("x")
    assert (refusal.value.code, refusal.value.status) == ("unknown-node", 404)


async def test_door_refusal_that_is_not_the_doors_is_still_a_door_error(door: FakeDoor) -> None:
    door.answers["/projection"] = (502, "bad gateway")
    with pytest.raises(DoorError) as refusal:
        await DoorClient(door.url).projection()
    assert (refusal.value.code, refusal.value.status) == ("http", 502)


async def test_door_that_is_gone_is_unreachable(door: FakeDoor) -> None:
    url = door.url
    await asyncio.to_thread(door.close)
    with pytest.raises(DoorError) as refusal:
        await DoorClient(url, timeout=2).projection()
    assert refusal.value.code == "unreachable"
