"""A store opened by the native binding (`pip install egraph-sdk[drivers]`), written and read in the SDK's models.

The binding speaks JSON text at its border; this client encodes a `Graph` on the way in and decodes a `Node` or a
`Graph` on the way out, so a caller never handles a contract document by hand. Open the driver with the binding and
hand it in: `StoreClient(await egraph.cypher("ladybug", scope="code"))`.
"""

import msgspec
from beartype import beartype

from egraph_sdk.clients.ports import Direction, DriverPort
from egraph_sdk.models.graph import Graph, Node


@beartype
class StoreClient:
    """One open store, in the SDK's types."""

    def __init__(self, driver: DriverPort) -> None:
        self._driver = driver

    @property
    def engine(self) -> str:
        """The engine's name."""
        return self._driver.engine

    async def ingest(self, graph: Graph) -> None:
        """Ingest `graph` into the store's scope, replacing what the scope held and nothing else."""
        await self._driver.ingest(msgspec.json.encode(graph))

    async def lookup(self, id: str) -> Node | None:
        """The node `id`, or `None`."""
        return None if (text := await self._driver.lookup(id)) is None else msgspec.json.decode(text, type=Node)

    async def neighbours(self, id: str, direction: Direction = "out", kind: str | None = None) -> frozenset[str]:
        """The ids one edge from `id` in `direction`, over edges labelled `kind` when given."""
        return await self._driver.neighbours(id, direction, kind)

    async def pattern(self, source: str, kind: str, target: str, name: str | None = None) -> frozenset[tuple[str, str]]:
        """The id pairs an edge labelled `kind` joins from a `source`-labelled node to a `target`-labelled one."""
        return await self._driver.pattern(source, kind, target, name)

    async def path(self, source: str, target: str) -> list[str] | None:
        """A shortest path by hops from `source` to `target`, following edge direction, or `None`."""
        return await self._driver.path(source, target)

    async def subgraph(self, id: str, hops: int = 1, direction: Direction = "both") -> Graph:
        """The nodes within `hops` of `id` and every edge among them."""
        return msgspec.json.decode(await self._driver.subgraph(id, hops, direction), type=Graph)
