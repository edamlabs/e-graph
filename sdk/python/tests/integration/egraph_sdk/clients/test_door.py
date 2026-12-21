import asyncio
import json
from collections.abc import Awaitable, Callable
from pathlib import Path

import pytest

from egraph_sdk.clients.door import DoorClient
from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Depth, Span
from egraph_sdk.models.job import JobState


async def test_door_serves_the_layers_the_view_left_out(
    scan: Callable[..., Path], annotators: Callable[..., Path], serving: Callable[[Path], Awaitable[str]]
) -> None:
    out = scan("lazy", annotators(("sdk_chars.py",)))
    graph = json.loads((out / "graph.json").read_text())
    root = next(n["id"] for n in graph["nodes"] if n["parent"] is None)
    door = DoorClient(await serving(out))

    own = await door.annotations(root, ns=["acme.chars"])
    below = await door.annotations(root, depth=Depth.SUBTREE, ns=["acme.chars"])

    assert (await door.projection()) is not None
    assert set(below.layers) >= set(own.layers)
    assert len(below.layers) > 1, "a subtree answers more than its root"
    total = below.rollups[root]["acme.chars"]["chars"]
    assert total == sum(
        value for layers in below.layers.values() if isinstance(value := layers["acme.chars"]["chars"], int)
    )


async def test_door_refuses_an_unknown_node_with_its_code(
    scan: Callable[..., Path], annotators: Callable[..., Path], serving: Callable[[Path], Awaitable[str]]
) -> None:
    door = DoorClient(await serving(scan("refusal", annotators(("sdk_chars.py",)))))
    with pytest.raises(DoorError) as refusal:
        await door.annotations("no-such-node")
    assert (refusal.value.code, refusal.value.status) == ("unknown-node", 404)


async def test_door_serves_the_literal_text_of_a_function_from_its_root(
    scan: Callable[..., Path], serving: Callable[..., Awaitable[str]]
) -> None:
    root = Path(__file__).parents[6] / "crates/kernel/src"
    out = scan("content")
    graph = json.loads((out / "graph.json").read_text())
    function = next(n for n in graph["nodes"] if n["label"] == "Function")
    door = DoorClient(await serving(out, "--root", str(root)))

    reply = await door.content(function["id"])

    span = reply.content[function["id"]]
    assert isinstance(span, Span)
    raw = (root / span.uri).read_bytes()
    assert span.text == raw[span.start : span.end].decode()
    assert "fn " in span.text


def top_of(out: Path) -> str:
    """The first node with no parent in a scan's graph."""
    return next(n["id"] for n in json.loads((out / "graph.json").read_text())["nodes"] if n["parent"] is None)


async def test_door_async_annotate_over_a_subtree_is_the_inline_document(
    scan: Callable[..., Path], tally: Callable[..., Path], serving: Callable[..., Awaitable[str]], tmp_path: Path
) -> None:
    out = scan("cascade")
    top = top_of(out)
    door = DoorClient(await serving(out, "--annotators", str(tally()), "--jobs", str(tmp_path / "jobs")))

    inline = await door.annotate(top, "probe.tally", depth=Depth.SUBTREE)
    job = await door.annotate(top, "probe.tally", depth=Depth.SUBTREE, wait=False)
    ended = await job.wait(timeout=60)

    assert ended.state is JobState.DONE
    assert await job.result() == inline
    assert inline.nodes[top]["size"] == (await door.load(top, depth=Depth.SUBTREE)).nodes


async def test_door_annotate_past_the_inline_limit_waits_on_a_job_for_the_same_document(
    scan: Callable[..., Path], tally: Callable[..., Path], serving: Callable[..., Awaitable[str]], tmp_path: Path
) -> None:
    out = scan("limit")
    top = top_of(out)
    big = DoorClient(await serving(out, "--annotators", str(tally()), "--jobs", str(tmp_path / "big")))
    small = DoorClient(
        await serving(out, "--annotators", str(tally(inline_limit=3)), "--jobs", str(tmp_path / "small"))
    )

    assert await small.annotate(top, "probe.tally", depth=Depth.SUBTREE, wait=60) == await big.annotate(
        top, "probe.tally", depth=Depth.SUBTREE
    )


async def test_door_cancelled_job_asked_again_runs_to_done(
    scan: Callable[..., Path], tally: Callable[..., Path], serving: Callable[..., Awaitable[str]], tmp_path: Path
) -> None:
    out = scan("again")
    top = top_of(out)
    door = DoorClient(await serving(out, "--annotators", str(tally(nap=0.2)), "--jobs", str(tmp_path / "jobs")))

    first = await door.annotate(top, "probe.tally", depth=Depth.SUBTREE, wait=False)
    while (await first.status()).state is not JobState.RUNNING:
        await asyncio.sleep(0.02)
    assert (await first.cancel()).state is JobState.CANCELLED
    with pytest.raises(DoorError) as refusal:
        await first.result()
    assert (refusal.value.code, refusal.value.status) == ("not-ready", 409)

    again = await door.annotate(top, "probe.tally", depth=Depth.SUBTREE, wait=False)
    ended = await again.wait(timeout=60)

    assert (again.id, ended.state) == (first.id, JobState.DONE)
    assert (await again.result()).nodes[top]["size"] == (await door.load(top, depth=Depth.SUBTREE)).nodes


async def test_door_refuses_async_without_a_jobs_directory_and_an_unknown_job(
    scan: Callable[..., Path], tally: Callable[..., Path], serving: Callable[..., Awaitable[str]], tmp_path: Path
) -> None:
    out = scan("nojobs")
    top = top_of(out)
    bare = DoorClient(await serving(out, "--annotators", str(tally())))
    with pytest.raises(DoorError) as refusal:
        await bare.annotate(top, "probe.tally", wait=False)
    assert (refusal.value.code, refusal.value.status) == ("no-jobs", 404)

    kept = DoorClient(await serving(out, "--annotators", str(tally()), "--jobs", str(tmp_path / "jobs")))
    with pytest.raises(DoorError) as refusal:
        await kept.job("ffff").status()
    assert (refusal.value.code, refusal.value.status) == ("unknown-job", 404)


async def test_door_content_too_large_inline_is_a_job_with_the_same_text(
    scan: Callable[..., Path], tally: Callable[..., Path], serving: Callable[..., Awaitable[str]], tmp_path: Path
) -> None:
    root = Path(__file__).parents[6] / "crates/kernel/src"
    out = scan("bigcontent")
    top = top_of(out)
    args = ("--root", str(root), "--annotators", str(tally(inline_limit=3)), "--jobs", str(tmp_path / "jobs"))
    door = DoorClient(await serving(out, *args))
    inline = await DoorClient(await serving(out, "--root", str(root))).content(top, depth=Depth.SUBTREE)

    with pytest.raises(DoorError) as refusal:
        await door.content(top, depth=Depth.SUBTREE)
    job = await door.content(top, depth=Depth.SUBTREE, async_=True)
    await job.wait(timeout=60)
    read = await job.result()

    assert refusal.value.code == "too-large"
    assert read == inline
    assert len(read.content) > 1
