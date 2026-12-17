import sys
from pathlib import Path

import pytest

from egraph_sdk.clients.jobs import JobsClient
from egraph_sdk.errors import JobsError
from egraph_sdk.models.job import JobState
from egraph_sdk.models.manifest import Rollup

FAKE = Path(__file__).parents[3] / "resources" / "fake_egraph.py"


@pytest.fixture
def jobs(tmp_path: Path) -> JobsClient:
    return JobsClient(tmp_path, command=(sys.executable, str(FAKE)))


async def test_jobs_submit_answers_one_status_per_job(jobs: JobsClient, tmp_path: Path) -> None:
    submitted = await jobs.submit(tmp_path / "graph.json", tmp_path / "annotators.toml")
    assert [(s.id, s.state) for s in submitted] == [("a1", JobState.QUEUED), ("b2", JobState.QUEUED)]


async def test_jobs_result_is_the_annotation_document(jobs: JobsClient) -> None:
    document = await jobs.result("a1")
    assert document.schema == "annotation/0.1"
    assert document.namespace.rollup == {"k": Rollup.SUM}
    assert (document.graph, document.nodes) == ({"k": 1}, {"n1": {"k": 2}})


async def test_jobs_cancel_answers_the_status_it_left(jobs: JobsClient) -> None:
    assert (await jobs.cancel("a1")).state is JobState.CANCELLED


async def test_jobs_wait_polls_until_the_job_ended(jobs: JobsClient) -> None:
    ended = await jobs.wait("a1", every=0.01)
    assert ended.state is JobState.DONE
    assert ended.state.ended


async def test_jobs_wait_gives_up_at_its_deadline(jobs: JobsClient, tmp_path: Path) -> None:
    ### `status` is running on its first answer only; a deadline shorter than one poll never sees it end.
    with pytest.raises(TimeoutError):
        await jobs.wait("a1", every=5, timeout=0.05)


async def test_jobs_failure_is_what_egraph_said(jobs: JobsClient) -> None:
    with pytest.raises(JobsError, match="no job `nope`") as failure:
        await jobs.status("nope")
    assert failure.value.status == 1


async def test_jobs_missing_binary_is_a_jobs_error(tmp_path: Path) -> None:
    with pytest.raises(JobsError, match="cannot start"):
        await JobsClient(tmp_path, command=("/nonexistent/egraph",)).status("a1")
