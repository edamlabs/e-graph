"""e-graph for Python: ingest a `graph/0.1` document into a store and ask it the five basic questions, asyncio-native.

A contract document (a graph, a node, a subgraph, a relabel map) crosses as JSON text; every store call is awaitable.
"""

from collections.abc import Awaitable
from os import PathLike
from typing import Literal, final

type Document = str | bytes
type Direction = Literal["out", "in", "both"]

class DriverError(Exception):
    """A store refused a request, in its own words."""

@final
class Driver:
    """An open store: a Cypher engine, a triple store, or the in-process oracle."""

    @property
    def engine(self) -> str:
        """The engine's name: `neo4j`, `memgraph`, `ladybug`, `oxigraph`, `qlever`, `fuseki`, `remote` or `reference`."""

    def ingest(self, graph: Document) -> Awaitable[None]:
        """Ingest a `graph/0.1` document into the store's scope, replacing what the scope held and nothing else."""

    def lookup(self, id: str) -> Awaitable[str | None]:
        """The node `id` as `graph/0.1` JSON text, or `None`."""

    def neighbours(self, id: str, direction: Direction = "out", kind: str | None = None) -> Awaitable[frozenset[str]]:
        """The ids one edge from `id` in `direction`, over edges labelled `kind` when given."""

    def pattern(
        self, source: str, kind: str, target: str, name: str | None = None
    ) -> Awaitable[frozenset[tuple[str, str]]]:
        """The id pairs an edge labelled `kind` joins from a node labelled `source` to one labelled `target`."""

    def path(self, source: str, target: str) -> Awaitable[list[str] | None]:
        """A shortest path by hops, following edge direction: its ids, or `None` when `target` is out of reach."""

    def subgraph(self, id: str, hops: int = 1, direction: Direction = "both") -> Awaitable[str]:
        """The nodes within `hops` (1 to 3) of `id` and every edge among them, as `graph/0.1` JSON text."""

def cypher(
    engine: Literal["neo4j", "memgraph", "ladybug"],
    uri: str | None = None,
    *,
    mode: Literal["typed", "flat"] = "typed",
    prefix: str | None = None,
    scope: str | None = None,
    dialect: Literal["cypher", "gql"] = "cypher",
    user: str | None = None,
    password: str | None = None,
    threads: int = 1,
) -> Awaitable[Driver]:
    """Open a Cypher engine: a server at `uri` (the pinned test server when absent), or Ladybug in process."""

def sparql(
    engine: Literal["oxigraph", "qlever", "fuseki"],
    work: str | PathLike[str] | None = None,
    *,
    mode: Literal["typed", "flat"] = "typed",
    base: str | None = None,
    scope: str | None = None,
) -> Awaitable[Driver]:
    """Open a triple store: Oxigraph in process, or QLever and Fuseki in the pinned containers the driver starts."""

def endpoint(
    query: str,
    store: str,
    *,
    mode: Literal["typed", "flat"] = "typed",
    base: str | None = None,
    scope: str | None = None,
    user: str | None = None,
    password: str | None = None,
) -> Awaitable[Driver]:
    """Open a user's own SPARQL 1.1 endpoint: SELECTs at `query`, Graph Store protocol writes at `store`."""

def reference() -> Driver:
    """The oracle as a driver: it answers from the last graph ingested, in process, as every driver must."""

def relabel(graph: Document, rules: Document) -> tuple[str, list[str], list[str]]:
    """`graph` renamed by a `relabel/0.1` map: the graph as JSON text, then the node and edge keys that matched nothing."""

def scan(
    root: str | PathLike[str],
    *,
    domain: Literal["filesystem", "ontology"] = "filesystem",
    hidden: bool = False,
    ignores: bool = False,
    tokens: Literal["estimate", "o200k"] = "estimate",
    reading: Literal["containment", "layers"] = "containment",
    reason: bool = False,
    cache: str | PathLike[str] | None = None,
) -> tuple[str, str]:
    """The tree (or one file) at `root` through `domain`: its `graph/0.1` and `view/0.1` as JSON text."""
