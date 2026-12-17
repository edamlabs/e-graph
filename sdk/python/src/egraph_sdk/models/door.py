"""The serve door's answers: annotation layers and roll-ups, and the source text a node came from."""

from enum import StrEnum

import msgspec

from egraph_sdk.models.graph import Layers


class Depth(StrEnum):
    """Whose layers a lookup answers: the node's alone, or those of every node under it."""

    NODE = "node"
    SUBTREE = "subtree"


class Staleness(StrEnum):
    """Why a node's text is not there: the file changed since the scan, or is gone."""

    STALE = "stale"
    MISSING = "missing"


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
