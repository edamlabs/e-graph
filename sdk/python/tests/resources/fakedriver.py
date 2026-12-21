"""A driver that answers from fixed texts and records what it was given: the `DriverPort` a unit test hands in."""

from dataclasses import dataclass, field

from egraph_sdk.clients.ports import Direction


@dataclass
class FakeDriver:
    """Answers each question with what the test set; keeps every ingested document."""

    node: str | None = None
    graph: str = '{"schema": "graph/0.1", "nodes": [], "edges": []}'
    ingested: list[bytes] = field(default_factory=list)
    asked: list[tuple[object, ...]] = field(default_factory=list)
    engine: str = "fake"

    async def ingest(self, graph: str | bytes) -> None:
        self.ingested.append(graph if isinstance(graph, bytes) else graph.encode())

    async def lookup(self, id: str) -> str | None:
        self.asked.append(("lookup", id))
        return self.node

    async def neighbours(self, id: str, direction: Direction = "out", kind: str | None = None) -> frozenset[str]:
        self.asked.append(("neighbours", id, direction, kind))
        return frozenset({"b"})

    async def pattern(self, source: str, kind: str, target: str, name: str | None = None) -> frozenset[tuple[str, str]]:
        self.asked.append(("pattern", source, kind, target, name))
        return frozenset({("a", "b")})

    async def path(self, source: str, target: str) -> list[str] | None:
        self.asked.append(("path", source, target))
        return [source, target]

    async def subgraph(self, id: str, hops: int = 1, direction: Direction = "both") -> str:
        self.asked.append(("subgraph", id, hops, direction))
        return self.graph
