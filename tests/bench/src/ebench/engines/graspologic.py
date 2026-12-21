"""graspologic-native: the Rust Leiden that Microsoft GraphRAG runs for its communities."""

from collections.abc import Callable, Mapping
from importlib.metadata import version

import graspologic_native as gn
import numpy as np

from ebench.contract import Algorithm
from ebench.problem import Problem

SEED = 1


class GraspologicEngine:
    """Leiden over an edge list of strings, the shape the library takes."""

    name = "graspologic-native"
    version = version("graspologic-native")

    def __init__(self) -> None:
        self.algorithms: Mapping[Algorithm, Callable[[list[tuple[str, str, float]], Problem], np.ndarray]] = {
            Algorithm.LOUVAIN: self._run_louvain,
        }
        self.reasons: Mapping[Algorithm, str] = {
            a: "only community detection (Leiden)" for a in Algorithm if a is not Algorithm.LOUVAIN
        }

    def _run_louvain(self, edges: list[tuple[str, str, float]], problem: Problem) -> np.ndarray:
        ### Leiden stands for Louvain: same objective, the library has no other. A vertex on no edge is a group alone.
        _, found = gn.leiden(edges, seed=SEED)
        labels = np.arange(problem.size, dtype=np.int64) + (max(found.values(), default=-1) + 1)
        labels[[int(v) for v in found]] = list(found.values())
        return labels

    ############################################################

    ##### PUBLIC #####

    def build(self, problem: Problem) -> list[tuple[str, str, float]]:
        """The edges as strings; the library has no graph object."""
        weights = np.ones(len(problem.src)) if problem.weights is None else problem.weights
        return [
            (str(a), str(b), w)
            for a, b, w in zip(problem.src.tolist(), problem.dst.tolist(), weights.tolist(), strict=True)
        ]
