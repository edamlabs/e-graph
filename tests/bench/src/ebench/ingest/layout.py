"""A Graphalytics dataset written as it streams in, with the typed sidecars retrieval queries need.

`<name>.v` and `<name>.e` are the graph (ids from 1, edges in the order they arrive, none merged). Beside them, one
line per vertex or per edge, in the same order:

- `<name>.vlabel`: `id<TAB>label`, the vertex's label, one line per line of `.v`.
- `<name>.etype`: `type`, the edge's type, line `i` for the edge on line `i` of `.e`.
- `<name>.ids`: `id<TAB>key`, the source's own identifier of each keyed vertex.
- `<name>.vgraph`: `id<TAB>graph`, the graph a vertex came from, when many graphs were joined into one; such a
  layout holds blocks of anonymous vertices only (a vertex is told by its graph and its place in it), so no `.ids`.
"""

from collections import Counter, deque
from collections.abc import Iterable, Sequence
from contextlib import ExitStack
from pathlib import Path
from types import TracebackType
from typing import IO, Self

PROPERTIES = (
    "graph.{n}.vertex-file = {n}.v\n"
    "graph.{n}.edge-file = {n}.e\n"
    "graph.{n}.meta.vertices = {v}\n"
    "graph.{n}.meta.edges = {e}\n"
    "graph.{n}.meta.dropped-edges = {d}\n"
    "graph.{n}.directed = true\n"
    "graph.{n}.algorithms = bfs, scc, wcc, layers\n"
    "graph.{n}.bfs.source-vertex = {s}\n"
)


class Layout:
    """Vertices are declared before the edges between them; an edge to an undeclared key is dropped and counted."""

    def __init__(self, out: Path, graphs: bool = False) -> None:
        self._out, self._name, self._graphs = out, out.name, graphs
        self._number: dict[str, int] = {}
        self._vertices = self._edges = self._dropped = 0
        self._degree: Counter[int] = Counter()

    def __enter__(self) -> Self:
        self._out.mkdir(parents=True, exist_ok=True)
        self._stack = ExitStack()
        suffixes = ["v", "e", "vlabel", "etype", *(["vgraph"] if self._graphs else ["ids"])]
        self._files: dict[str, IO[str]] = {
            s: self._stack.enter_context((self._out / f"{self._name}.{s}").open("w", encoding="utf-8"))
            for s in suffixes
        }
        return self

    def __exit__(
        self, kind: type[BaseException] | None, error: BaseException | None, trace: TracebackType | None
    ) -> None:
        self._stack.close()
        if error is not None:
            return
        busiest = min(self._degree.items(), key=lambda kv: (-kv[1], kv[0]), default=(1, 0))[0]
        text = PROPERTIES.format(n=self._name, v=self._vertices, e=self._edges, d=self._dropped, s=busiest)
        (self._out / f"{self._name}.properties").write_text(text)

    def _vertex_lines(self, first: int, labels: Sequence[str], graph: int | None) -> None:
        ids = range(first, first + len(labels))
        self._files["v"].writelines(f"{i}\n" for i in ids)
        self._files["vlabel"].writelines(f"{i}\t{label}\n" for i, label in zip(ids, labels, strict=True))
        self._graphs and self._files["vgraph"].writelines(f"{i}\t{graph}\n" for i in ids)
        self._vertices += len(labels)

    ############################################################

    ##### PUBLIC #####

    def vertex(self, key: str, label: str, graph: int | None = None) -> int:
        """The id of the vertex of a source key; declared on first sight, a later declaration changes nothing."""
        known = self._number.get(key)
        if known is not None:
            return known
        number = self._number[key] = self._vertices + 1
        self._vertex_lines(number, [label], graph)
        self._files["ids"].write(f"{number}\t{key}\n")
        return number

    def block(self, labels: Sequence[str], graph: int) -> int:
        """Vertices without a key, one per label, all of one graph; the id of the first, the rest follow in order."""
        first = self._vertices + 1
        self._vertex_lines(first, labels, graph)
        return first

    def link(self, source: int, target: int, kind: str) -> None:
        """One edge between two ids."""
        self.links([source], [target], kind)

    def links(self, sources: Sequence[int], targets: Sequence[int], kind: str) -> None:
        """Edges between ids, all of one type."""
        self._files["e"].writelines(f"{a} {b}\n" for a, b in zip(sources, targets, strict=True))
        self._files["etype"].writelines(f"{kind}\n" for _ in sources)
        self._degree.update(sources)
        self._edges += len(sources)

    def vertices(self, rows: Iterable[tuple[str, str]]) -> None:
        """Every `(key, label)` declared."""
        deque((self.vertex(key, label) for key, label in rows), maxlen=0)

    def edges(self, rows: Iterable[tuple[str, str, str]]) -> None:
        """Every `(source key, target key, type)` linked."""
        deque((self.edge(a, b, kind) for a, b, kind in rows), maxlen=0)

    def edge(self, source: str, target: str, kind: str) -> bool:
        """An edge between two keys; false, and counted, when either was never declared."""
        a, b = self._number.get(source), self._number.get(target)
        if a is None or b is None:
            self._dropped += 1
            return False
        self.link(a, b, kind)
        return True
