"""OGB ogbg-code2 (one AST per Python method, as JSON lines) to one disjoint-union Graphalytics dataset."""

import json
from collections import deque
from collections.abc import Iterator
from functools import partial
from itertools import chain, count
from pathlib import Path

from ebench.ingest.bank import BANK
from ebench.ingest.layout import Layout

OGB = BANK["ogb"]


class OgbIngest:
    """Every graph keeps its own vertices, numbered in order; `<name>.vgraph` says which graph each belongs to."""

    def __init__(self, raw: Path, out: Path) -> None:
        self._files, self._out = sorted(raw.glob("*.jsonl")), out

    @staticmethod
    def _run_lines(path: Path) -> Iterator[str]:
        with path.open(encoding="utf-8") as stream:
            yield from stream

    @staticmethod
    def _run_graph(layout: Layout, graph: int, line: str) -> None:
        document = json.loads(line)
        first = layout.block([node[0] for node in document[OGB["label-field"]]], graph)
        sources, targets = document[OGB["edges-field"]]
        layout.links([first + a for a in sources], [first + b for b in targets], OGB["edge"])

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write the dataset and its sidecars into the output directory, which names it; returns that directory."""
        with Layout(self._out, graphs=True) as layout:
            deque(
                map(partial(self._run_graph, layout), count(), chain.from_iterable(map(self._run_lines, self._files))),
                maxlen=0,
            )
        return self._out
