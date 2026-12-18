"""What an annotator declares about itself: the manifest of the stdio protocol (`api_version` 1)."""

from enum import StrEnum
from typing import Final

import msgspec

from egraph_sdk.models.graph import Json

API_VERSION: Final = 1


class Scope(StrEnum):
    """What an annotator reads: one source, one node, one subtree, or the whole graph."""

    SOURCE = "source"
    NODE = "node"
    PARTITION = "partition"
    GRAPH = "graph"


class Mode(StrEnum):
    """Whether the result is in the emitted graph, or lands later as a job's document."""

    DIRECT = "direct"
    JOB = "job"


class Content(StrEnum):
    """What literal text an annotator is handed: none, or the text its node stands for (node scope, direct scan)."""

    NONE = "none"
    NODE = "node"


class Cascade(StrEnum):
    """Whether a node annotator runs children first and is handed what it wrote for each node's children."""

    NONE = "none"
    UP = "up"


class Rollup(StrEnum):
    """How a key aggregates up the containment, over a node and everything below it."""

    COUNT = "count"
    SUM = "sum"
    MIN = "min"
    MAX = "max"
    ANY = "any"
    ALL = "all"
    SET = "set"


class Namespace(msgspec.Struct, frozen=True, omit_defaults=True):
    """The namespace an annotator writes: one writer each. Roll-up and schema are derived from its `Values`."""

    name: str
    version: str
    provenance: str | None = None
    rollup: dict[str, Rollup] = {}
    schema: dict[str, Json] | None = None


class Manifest(msgspec.Struct, frozen=True):
    """The answer to `{"op": "manifest"}`; `api_version` is required by the engine, so nothing is omitted."""

    namespace: Namespace
    scope: Scope
    mode: Mode = Mode.DIRECT
    stage: int = 0
    reads: tuple[str, ...] = ()
    languages: tuple[str, ...] = ()
    content: Content = Content.NONE
    cascade: Cascade = Cascade.NONE
    api_version: int = API_VERSION
