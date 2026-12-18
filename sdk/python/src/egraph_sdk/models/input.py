"""What one call reads, exactly as the engine serializes it: the scope names the variant, so none is tagged."""

import msgspec

from egraph_sdk.models.graph import Edge, Graph, Json, Layers, Node


class SourceInput(msgspec.Struct, frozen=True):
    """One source beside the parse; `path` is its uri."""

    path: str
    text: str


class NodeInput(msgspec.Struct, frozen=True):
    """One node of the frozen graph, nearest ancestor first, with the relations it takes part in."""

    node: Node
    ancestors: tuple[Node, ...] = ()
    incoming: tuple[Edge, ...] = ()
    outgoing: tuple[Edge, ...] = ()
    reads: Layers = {}
    content: str | None = None
    below: dict[str, dict[str, Json]] = {}


class PartitionInput(msgspec.Struct, frozen=True):
    """A root container and everything below it, with every edge that touches the subtree."""

    root: Node
    nodes: tuple[Node, ...] = ()
    edges: tuple[Edge, ...] = ()
    reads: dict[str, Layers] = {}


class GraphInput(msgspec.Struct, frozen=True):
    """The whole graph, with what earlier stages wrote."""

    graph: Graph
