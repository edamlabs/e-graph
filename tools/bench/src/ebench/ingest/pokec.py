"""SNAP soc-Pokec to a Graphalytics dataset: friendships over profiles, with the profile columns beside."""

from collections.abc import Iterator
from pathlib import Path

from ebench.ingest.bank import BANK
from ebench.ingest.layout import Layout
from ebench.ingest.table import Table

POKEC = BANK["pokec"]
TAB = "\t"


class PokecIngest:
    """Every profile is a vertex, every friendship a directed edge; the kept profile columns go to `<name>.vprops`."""

    def __init__(self, raw: Path, out: Path) -> None:
        self._raw, self._out = raw, out

    def _run_profiles(self) -> Iterator[list[str]]:
        return Table.rows(self._raw / POKEC["profiles"], TAB)

    def _run_props(self, row: list[str]) -> str:
        cells = (row[i] if i < len(row) else POKEC["null"] for i in POKEC["properties"].values())
        return TAB.join("" if cell == POKEC["null"] else cell for cell in cells)

    ############################################################

    ##### PUBLIC #####

    def run(self) -> Path:
        """Write the dataset and its sidecars into the output directory, which names it; returns that directory."""
        with Layout(self._out) as layout:
            layout.vertices((row[0], POKEC["label"]) for row in self._run_profiles())
            layout.edges((a, b, POKEC["edge"]) for a, b in Table.rows(self._raw / POKEC["relationships"], TAB))
        with (self._out / f"{self._out.name}.vprops").open("w", encoding="utf-8") as sink:
            sink.write(TAB.join(["id", *POKEC["properties"]]) + "\n")
            sink.writelines(f"{i}{TAB}{self._run_props(row)}\n" for i, row in enumerate(self._run_profiles(), 1))
        return self._out
