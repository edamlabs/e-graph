"""`make bench-data SET=retrieval`, second half: the fetched groups converted to Graphalytics datasets with sidecars."""

import argparse
import time
from collections.abc import Mapping, Sequence
from pathlib import Path
from types import MappingProxyType
from typing import Final, Protocol

from ebench.fetch import MANIFEST, Fetcher, Kind
from ebench.ingest.finbench import FinbenchIngest
from ebench.ingest.graph4code import GraphIngest
from ebench.ingest.ogb import OgbIngest
from ebench.ingest.pokec import PokecIngest
from ebench.ingest.snb import SnbIngest
from ebench.ingest.swh import SwhIngest


class Ingest(Protocol):
    """What a converter is: built over a group's raw directory and its output directory, it writes and returns it."""

    def __init__(self, raw: Path, out: Path) -> None: ...

    def run(self) -> Path: ...


CONVERTERS: Final[Mapping[str, type[Ingest]]] = MappingProxyType(
    {
        "snb": SnbIngest,
        "finbench": FinbenchIngest,
        "pokec": PokecIngest,
        "ogb": OgbIngest,
        "graph4code": GraphIngest,
        "swh": SwhIngest,
    }
)


class Retrieval:
    """Converts each fetched group once; a group whose `.properties` exists is done (that file is written last)."""

    def __init__(self, root: Path, manifest: Path = MANIFEST) -> None:
        self._root = root
        self._converters = {e.group: e.convert for e in Fetcher(root, manifest).entries(Kind.RETRIEVAL) if e.convert}

    def _run_group(self, group: str) -> Path:
        out = self._root / group
        done = (out / f"{group}.properties").exists()
        started = time.perf_counter()
        done or CONVERTERS[self._converters[group]](self._root / "_raw" / group, out).run()
        print(f"{group}: {'kept' if done else f'converted in {time.perf_counter() - started:.1f}s'}")
        return out

    ############################################################

    ##### PUBLIC #####

    def run(self, groups: Sequence[str] = ()) -> list[Path]:
        """The directories of the named groups (all the fetched ones when none), converted."""
        return [
            self._run_group(g) for g in groups or [g for g in self._converters if (self._root / "_raw" / g).is_dir()]
        ]


def main() -> None:
    """`python -m ebench.retrieval <root> [group …]`: print each dataset directory."""
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("groups", nargs="*")
    args = parser.parse_args()
    print(*Retrieval(args.root).run(args.groups), sep="\n")


if __name__ == "__main__":
    main()
