"""LDBC FinBench (the `snapshot/` tables) to a Graphalytics dataset with label and type sidecars."""

from collections.abc import Iterator, Mapping
from itertools import chain
from pathlib import Path
from typing import Any

from ebench.ingest.bank import BANK
from ebench.ingest.layout import Layout
from ebench.ingest.table import Table

FIN = BANK["finbench"]


class FinbenchIngest:
    """A vertex table's first column is the id, an edge table's first two are its ends; the bank names both kinds."""

    def __init__(self, raw: Path, out: Path) -> None:
        self._snapshot, self._out = next(raw.glob("*/snapshot")), out

    def _run_vertices(self, table: Mapping[str, Any]) -> Iterator[tuple[str, str]]:
        rows = Table.body(self._snapshot / table["file"], FIN["delimiter"])
        return ((f"{table['label']}:{row[0]}", table["label"]) for row in rows)

    def _run_edges(self, table: Mapping[str, Any]) -> Iterator[tuple[str, str, str]]:
        rows = Table.body(self._snapshot / table["file"], FIN["delimiter"])
        return ((f"{table['source']}:{row[0]}", f"{table['target']}:{row[1]}", table["type"]) for row in rows)

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write the dataset and its sidecars into the output directory, which names it; returns that directory."""
        with Layout(self._out) as layout:
            layout.vertices(chain.from_iterable(map(self._run_vertices, FIN["vertices"])))
            layout.edges(chain.from_iterable(map(self._run_edges, FIN["edges"])))
        return self._out
