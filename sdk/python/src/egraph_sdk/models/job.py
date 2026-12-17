"""The job API's answers: a job's status, and the `annotation/0.1` document it ends with."""

from enum import StrEnum

import msgspec

from egraph_sdk.models.graph import Json
from egraph_sdk.models.manifest import Namespace


class JobState(StrEnum):
    """Where a job is in its life."""

    QUEUED = "queued"
    RUNNING = "running"
    DONE = "done"
    FAILED = "failed"
    CANCELLED = "cancelled"

    @property
    def ended(self) -> bool:
        """Nothing more will happen to the job."""
        return self in {JobState.DONE, JobState.FAILED, JobState.CANCELLED}


class JobStatus(msgspec.Struct, frozen=True):
    """What `status` answers: the state, how far it is, which process works on it, and when."""

    id: str
    namespace: str
    state: JobState
    progress: float
    created_ms: int
    pid: int | None = None
    started_ms: int | None = None
    finished_ms: int | None = None
    message: str | None = None


class ErrorKind(StrEnum):
    """Why an annotator produced nothing for its target."""

    PANIC = "panic"
    TIMEOUT = "timeout"
    ERROR = "error"
    REFUSED = "refused"


class AnnotationError(msgspec.Struct, frozen=True):
    """A failed annotator, recorded where the run finished anyway."""

    namespace: str
    kind: ErrorKind
    message: str
    target: str | None = None


class Document(msgspec.Struct, frozen=True):
    """The `annotation/0.1` document of a job that ended."""

    schema: str
    namespace: Namespace
    graph: dict[str, Json] = {}
    nodes: dict[str, dict[str, Json]] = {}
    errors: tuple[AnnotationError, ...] = ()
    digest: str | None = None
