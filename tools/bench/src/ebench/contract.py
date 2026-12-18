"""The bench/1 contract: algorithms, how each is validated, an arm's result and an output as numbers."""

import json
from collections.abc import Mapping
from dataclasses import asdict, dataclass, fields
from enum import StrEnum, auto
from pathlib import Path
from types import MappingProxyType
from typing import Final

import numpy as np

SCHEMA: Final = "bench/1"
THREADS: Final = 4


class Algorithm(StrEnum):
    """What an arm may be asked; one word per algorithm, the CLI value."""

    BFS = auto()
    SCC = auto()
    WCC = auto()
    PAGERANK = auto()
    CDLP = auto()
    LOUVAIN = auto()
    LAYERS = auto()
    SSSP = auto()
    LCC = auto()


class Rule(StrEnum):
    """How two outputs of one algorithm are told equal."""

    EXACT = auto()
    PARTITION = auto()
    EPSILON = auto()
    MODULARITY = auto()


RULES: Final[Mapping[Algorithm, Rule]] = MappingProxyType(
    {
        Algorithm.BFS: Rule.EXACT,
        Algorithm.SSSP: Rule.EXACT,
        Algorithm.LAYERS: Rule.EXACT,
        Algorithm.SCC: Rule.PARTITION,
        Algorithm.WCC: Rule.PARTITION,
        Algorithm.CDLP: Rule.PARTITION,
        Algorithm.PAGERANK: Rule.EPSILON,
        Algorithm.LCC: Rule.EPSILON,
        Algorithm.LOUVAIN: Rule.MODULARITY,
    }
)

### The reference files of Graphalytics are named `<dataset>-<SUFFIX>`; SCC, layers and Louvain have none.
REFERENCE: Final[Mapping[Algorithm, str]] = MappingProxyType(
    {
        Algorithm.BFS: "BFS",
        Algorithm.WCC: "WCC",
        Algorithm.PAGERANK: "PR",
        Algorithm.CDLP: "CDLP",
        Algorithm.LCC: "LCC",
        Algorithm.SSSP: "SSSP",
    }
)


class Unsupported(Exception):
    """An engine cannot answer this algorithm on this dataset; the message says why."""


@dataclass(frozen=True, slots=True)
class Output:
    """One value per vertex, ascending by vertex id."""

    ids: np.ndarray
    values: np.ndarray

    @classmethod
    def read(cls, path: Path) -> "Output":
        """An output read from `vertex<TAB-or-space>value` lines; integers when every value is one, else floats."""
        tokens = path.read_text().split()
        ids, raw = tokens[0::2], tokens[1::2]
        try:
            values = np.array(raw, dtype=np.int64)
        except ValueError:
            values = np.array(raw, dtype=np.float64)
        return cls(np.array(ids, dtype=np.int64), values)

    def sorted(self) -> "Output":
        """The same output ordered by vertex id."""
        order = np.argsort(self.ids, kind="stable")
        return Output(self.ids[order], self.values[order])


@dataclass(frozen=True, slots=True)
class Result:
    """`result.json` of an arm."""

    schema: str
    arm: str
    engine: str
    version: str
    algorithm: str
    dataset: str
    threads: int
    load_ms: float = 0.0
    project_ms: float = 0.0
    algorithm_ms: float = 0.0
    rss_kb: int | None = None
    output: str | None = None
    unsupported: bool = False
    notes: str = ""

    @classmethod
    def read(cls, path: Path) -> "Result":
        """The result written at `path`; fields the arm left out take their defaults."""
        raw = json.loads(path.read_text())
        return cls(**{f.name: raw[f.name] for f in fields(cls) if f.name in raw})

    def write(self, path: Path) -> None:
        """This result as `result.json`."""
        path.write_text(json.dumps({k: v for k, v in asdict(self).items() if v is not None}, indent=2))
