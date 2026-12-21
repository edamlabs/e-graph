"""LDBC SNB Interactive v1 (CsvBasic) to a Graphalytics dataset with label and type sidecars."""

from collections.abc import Iterator
from itertools import chain
from pathlib import Path

from ebench.ingest.bank import BANK
from ebench.ingest.layout import Layout
from ebench.ingest.table import Table

SNB = BANK["snb"]
ID = ".id"


class SnbIngest:
    """Entities become vertices labelled by their file, relations edges typed by the middle word of their file."""

    def __init__(self, raw: Path, out: Path) -> None:
        self._out = out
        snapshot = next(raw.glob("*/dynamic")).parent
        files = sorted(chain.from_iterable((snapshot / d).glob("*.csv") for d in ("static", "dynamic")))
        self._headers = {path: Table.header(path, SNB["delimiter"]) for path in files}

    def _run_vertices(self, path: Path) -> Iterator[tuple[str, str]]:
        word = path.name.split("_")[0]
        return ((f"{word}:{row[0]}", SNB["labels"][word]) for row in Table.body(path, SNB["delimiter"]))

    def _run_edges(self, path: Path, header: list[str]) -> Iterator[tuple[str, str, str]]:
        source, target = (h.removesuffix(ID).lower() for h in header[:2])
        kind = path.name.split("_")[1]
        return ((f"{source}:{row[0]}", f"{target}:{row[1]}", kind) for row in Table.body(path, SNB["delimiter"]))

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write the dataset and its sidecars into the output directory, which names it; returns that directory."""
        with Layout(self._out) as layout:
            layout.vertices(
                chain.from_iterable(self._run_vertices(p) for p, h in self._headers.items() if h[0] == "id")
            )
            layout.edges(
                chain.from_iterable(
                    self._run_edges(p, h) for p, h in self._headers.items() if h[0].endswith(ID) and h[1].endswith(ID)
                )
            )
        return self._out
