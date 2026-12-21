"""A dataset in LDBC Graphalytics layout: `<name>.v`, `.e`, `.properties` and the `<name>-<ALGO>` references."""

from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from ebench.contract import REFERENCE, Algorithm, Output


@dataclass(frozen=True, slots=True)
class Dataset:
    """A directory holding one Graphalytics graph; nothing is read until asked."""

    root: Path
    properties: Mapping[str, str]

    @classmethod
    def open(cls, root: Path) -> "Dataset":
        """The dataset in `root`, whose name is the directory's."""
        name = root.name
        lines = (line.split("=", 1) for line in (root / f"{name}.properties").read_text().splitlines() if "=" in line)
        prefix = f"graph.{name}."
        return cls(root, {k.strip().removeprefix(prefix): v.strip() for k, v in lines if k.strip().startswith(prefix)})

    @property
    def name(self) -> str:
        """The dataset's name."""
        return self.root.name

    @property
    def directed(self) -> bool:
        """Whether an edge goes one way."""
        return self.properties.get("directed", "true") == "true"

    def number(self, key: str) -> float | None:
        """A numeric property such as `pr.damping-factor`, or none."""
        return float(self.properties[key]) if key in self.properties else None

    @property
    def source(self) -> int | None:
        """The vertex id BFS and SSSP start from."""
        return next(
            (int(self.properties[k]) for k in ("bfs.source-vertex", "sssp.source-vertex") if k in self.properties), None
        )

    def vertices(self) -> np.ndarray:
        """Vertex ids in file order."""
        return np.fromstring((self.root / f"{self.name}.v").read_text(), dtype=np.int64, sep=" ")

    def edges(self) -> tuple[np.ndarray, np.ndarray | None]:
        """`(m, 2)` source and target ids as listed, and the weights when the file has a third column."""
        text = (self.root / f"{self.name}.e").read_text()
        width = len(text.partition("\n")[0].split())
        flat = np.fromstring(text, dtype=np.float64 if width > 2 else np.int64, sep=" ")
        table = flat.reshape(-1, width)
        return table[:, :2].astype(np.int64), (table[:, 2] if width > 2 else None)

    def reference(self, algorithm: Algorithm) -> Output | None:
        """The Graphalytics reference output of the algorithm, when the dataset ships one."""
        suffix = REFERENCE.get(algorithm)
        path = self.root / f"{self.name}-{suffix}"
        return Output.read(path).sorted() if suffix and path.exists() else None
