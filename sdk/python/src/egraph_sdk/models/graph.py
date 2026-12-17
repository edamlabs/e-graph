"""The graph as an annotator reads it: `graph/0.1` nodes and edges, decoded from the stdio inputs."""

import msgspec

### Any JSON value is the contract, and msgspec cannot decode a recursive alias: `object` it is.
type Json = object

type Layers = dict[str, dict[str, Json]]


class Node(msgspec.Struct, frozen=True):
    """A node: its label decides its role through the view; its traits are what the domain parsed."""

    id: str
    label: str
    name: str
    parent: str | None = None
    metrics: dict[str, float] = {}
    props: Json = None
    source: Json = None
    traits: dict[str, Json] = {}


class Edge(msgspec.Struct, frozen=True):
    """A relation: `from_` leans on `to` when its label orders."""

    from_: str = msgspec.field(name="from")
    to: str
    label: str
    weight: float = 1.0
    props: Json = None


class Signal(msgspec.Struct, frozen=True):
    """Something worth attention about nodes or edges."""

    id: str
    kind: str
    severity: str
    message: str | None = None
    nodes: tuple[str, ...] = ()
    edges: tuple[tuple[str, str], ...] = ()
    props: Json = None


class Annotations(msgspec.Struct, frozen=True):
    """What earlier stages wrote: the graph's layers, and each node's."""

    graph: Layers = {}
    nodes: dict[str, Layers] = {}


class Graph(msgspec.Struct, frozen=True):
    """A property graph that knows nothing about how it will be drawn."""

    schema: str
    nodes: tuple[Node, ...]
    edges: tuple[Edge, ...]
    domain: str | None = None
    title: str | None = None
    signals: tuple[Signal, ...] = ()
    annotations: Annotations = Annotations()
