"""An async client of the job API: `egraph jobs submit | status | result | cancel`, one process per call.

The jobs live in a directory the CLI owns, so the CLI is the API: this client adds no second reader of that store.
"""

import asyncio
import subprocess
from collections.abc import Sequence
from pathlib import Path

import msgspec
from beartype import beartype

from egraph_sdk.errors import JobsError
from egraph_sdk.models.job import Document, JobStatus


@beartype
class JobsClient:
    """Submits annotator jobs and follows them in the store at `dir`."""

    def __init__(self, dir: Path, *, command: Sequence[str] = ("egraph",)) -> None:
        self._dir = dir
        self._command = tuple(command)

    async def _common_call(self, *args: str) -> list[bytes]:
        """The stdout lines of `egraph jobs <args> --dir <dir>`; a nonzero exit is what it said on stderr."""
        try:
            process = await asyncio.create_subprocess_exec(
                *self._command,
                "jobs",
                *args,
                "--dir",
                str(self._dir),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
        except OSError as error:
            raise JobsError(f"cannot start `{' '.join(self._command)}`: {error}") from error
        try:
            out, err = await process.communicate()
        finally:
            ### A cancelled caller must not leave the child behind.
            process.kill() if process.returncode is None else None
            await process.wait()
        if process.returncode != 0:
            raise JobsError(err.decode().strip(), status=process.returncode)
        return out.splitlines()

    async def _common_one[T](self, kind: type[T], *args: str) -> T:
        [line] = await self._common_call(*args)
        return msgspec.json.decode(line, type=kind)

    ############################################################

    ##### PUBLIC #####

    async def submit(self, graph: Path, annotators: Path) -> list[JobStatus]:
        """Submit the job annotators of an `annotators.toml` over a graph: one status per job, queued."""
        lines = await self._common_call("submit", "--graph", str(graph), "--annotators", str(annotators))
        return [msgspec.json.decode(line, type=JobStatus) for line in lines]

    async def status(self, id: str) -> JobStatus:
        """Where a job is."""
        return await self._common_one(JobStatus, "status", id)

    async def result(self, id: str) -> Document:
        """The `annotation/0.1` document of a job that ended."""
        return await self._common_one(Document, "result", id)

    async def cancel(self, id: str) -> JobStatus:
        """Stop a job; the status it ends with."""
        return await self._common_one(JobStatus, "cancel", id)

    async def wait(self, id: str, *, every: float | int = 0.25, timeout: float | int | None = None) -> JobStatus:
        """Poll a job every `every` seconds until it ended; `TimeoutError` after `timeout` seconds."""
        async with asyncio.timeout(timeout):
            status = await self.status(id)
            while not status.state.ended:
                await asyncio.sleep(every)
                status = await self.status(id)
            return status
