import json
from collections.abc import Callable
from pathlib import Path

from egraph_sdk.clients.jobs import JobsClient
from egraph_sdk.models.job import JobState


async def test_jobs_sdk_annotator_runs_as_a_job_to_its_document(
    egraph: Path, scan: Callable[..., Path], annotators: Callable[..., Path], tmp_path: Path
) -> None:
    out = scan("plain")
    config = annotators(("sdk_variants.py", "job"))
    jobs = JobsClient(tmp_path / "jobs", command=(str(egraph),))

    [submitted] = await jobs.submit(out / "graph.json", config)
    ended = await jobs.wait(submitted.id, timeout=30)
    document = await jobs.result(submitted.id)

    assert (submitted.namespace, ended.state) == ("acme.job", JobState.DONE)
    assert document.namespace.rollup == {"nodes": "max"}
    assert document.graph == {"nodes": len(json.loads((out / "graph.json").read_text())["nodes"])}


async def test_jobs_cancel_stops_a_job_that_is_still_running(
    egraph: Path, scan: Callable[..., Path], annotators: Callable[..., Path], tmp_path: Path
) -> None:
    jobs = JobsClient(tmp_path / "jobs", command=(str(egraph),))
    [submitted] = await jobs.submit(scan("plain") / "graph.json", annotators(("sdk_variants.py", "job", "60")))

    cancelled = await jobs.cancel(submitted.id)

    assert cancelled.state is JobState.CANCELLED
    assert (await jobs.status(submitted.id)).state is JobState.CANCELLED
