"""A dataset as an in-process engine wants it: vertices numbered `0..n`, edges as positions, the parameters read."""

from dataclasses import dataclass

import numpy as np

from ebench.contract import Unsupported
from ebench.dataset import Dataset


@dataclass(frozen=True, slots=True)
class Problem:
    """What every engine builds its graph from; an undirected dataset lists each edge both ways."""

    ids: np.ndarray
    src: np.ndarray
    dst: np.ndarray
    weights: np.ndarray | None
    directed: bool
    source: int | None
    damping: float
    iterations: int

    @classmethod
    def of(cls, dataset: Dataset) -> "Problem":
        """The problem of a dataset: ids in file order, edge ends as positions in that order."""
        ids = dataset.vertices()
        edges, weights = dataset.edges()
        order = np.argsort(ids)
        position = order[np.searchsorted(ids[order], edges)]
        src, dst = position[:, 0], position[:, 1]
        both = not dataset.directed
        source = dataset.source
        return cls(
            ids=ids,
            src=np.concatenate([src, dst]) if both else src,
            dst=np.concatenate([dst, src]) if both else dst,
            weights=None if weights is None else (np.concatenate([weights, weights]) if both else weights),
            directed=dataset.directed,
            source=None if source is None else int(order[np.searchsorted(ids[order], source)]),
            damping=dataset.number("pr.damping-factor") or 0.85,
            iterations=int(dataset.number("pr.num-iterations") or 10),
        )

    @property
    def origin(self) -> int:
        """The position BFS and SSSP start from; a dataset without one cannot be asked for them."""
        if self.source is None:
            raise Unsupported("the dataset names no source vertex")
        return self.source

    @property
    def size(self) -> int:
        """How many vertices."""
        return len(self.ids)
