"""What a store client needs of a driver: the shape of `egraph.Driver`, met by the native binding or by a fake."""

from collections.abc import Awaitable
from typing import Literal, Protocol, runtime_checkable

type Direction = Literal["out", "in", "both"]


@runtime_checkable
class DriverPort(Protocol):
    """An open store that takes a `graph/0.1` as JSON text and answers the five questions, every call awaitable."""

    @property
    def engine(self) -> str:
        """The engine's name."""
        ...

    def ingest(self, graph: str | bytes) -> Awaitable[None]:
        """Ingest a `graph/0.1` document into the store's scope."""
        ...

    def lookup(self, id: str) -> Awaitable[str | None]:
        """The node as `graph/0.1` JSON text, or `None`."""
        ...

    def neighbours(self, id: str, direction: Direction = "out", kind: str | None = None) -> Awaitable[frozenset[str]]:
        """The ids one edge away."""
        ...

    def pattern(
        self, source: str, kind: str, target: str, name: str | None = None
    ) -> Awaitable[frozenset[tuple[str, str]]]:
        """The id pairs an edge of `kind` joins between two labels."""
        ...

    def path(self, source: str, target: str) -> Awaitable[list[str] | None]:
        """A shortest path's ids, or `None`."""
        ...

    def subgraph(self, id: str, hops: int = 1, direction: Direction = "both") -> Awaitable[str]:
        """The neighbourhood as `graph/0.1` JSON text."""
        ...
