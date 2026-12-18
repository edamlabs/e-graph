"""The serve door's answers: annotation layers and roll-ups, and the source text a node came from."""

from enum import StrEnum

import msgspec

from egraph_sdk.models.graph import Edge, Layers, Node
from egraph_sdk.models.job import JobStatus


class Depth(StrEnum):
    """Whose layers a lookup answers: the node's alone, or those of every node under it."""

    NODE = "node"
    SUBTREE = "subtree"


class Staleness(StrEnum):
    """Why a node's text is not there: the file changed since the scan, or is gone."""

    STALE = "stale"
    MISSING = "missing"


class Load(msgspec.Struct, frozen=True):
    """What a node, or its subtree, weighs before anything runs: nodes, nodes per level, bytes of source."""

    nodes: int
    levels: tuple[int, ...]
    bytes: int


class Cut(msgspec.Struct, frozen=True):
    """The structure of a slice: its nodes (the node first) and the edges between them."""

    node: str
    nodes: tuple[Node, ...]
    edges: tuple[Edge, ...]


class Submitted(msgspec.Struct, frozen=True):
    """An async ask accepted (202): the job's id and where it stands."""

    job: str
    status: JobStatus


class Slice(msgspec.Struct, frozen=True):
    """Per node reached, its own extrinsic layers and its roll-up over its subtree."""

    node: str
    layers: dict[str, Layers] = {}
    rollups: dict[str, Layers] = {}


class Span(msgspec.Struct, frozen=True):
    """The text of a node, read from its source."""

    uri: str
    start: int
    end: int
    text: str


class Gone(msgspec.Struct, frozen=True):
    """A node whose text cannot be given, and why."""

    uri: str
    state: Staleness


class Content(msgspec.Struct, frozen=True):
    """The text of a node, or of every node under it."""

    node: str
    content: dict[str, Span | Gone]
