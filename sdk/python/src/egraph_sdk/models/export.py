"""A slice of the graph taken out of a door: structure, layers and text together."""

import msgspec

from egraph_sdk.models.door import Gone, Span
from egraph_sdk.models.graph import Edge, Layers, Node


class Subgraph(msgspec.Struct, frozen=True):
    """The nodes under `node` (it first), the edges among them, the layers of those that carry any, and their text."""

    node: str
    nodes: tuple[Node, ...]
    edges: tuple[Edge, ...]
    layers: dict[str, Layers] = {}
    contents: dict[str, Span | Gone] = {}
