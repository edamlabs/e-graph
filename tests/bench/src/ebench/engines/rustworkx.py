"""rustworkx: the Rust-backed graph library of the Python world."""

from collections.abc import Callable, Mapping
from importlib.metadata import version
from typing import Final

import numpy as np
import rustworkx as rx

from ebench.contract import Algorithm
from ebench.ops.label import label_groups
from ebench.problem import Problem

UNREACHED: Final = np.iinfo(np.int64).max


class _Depth(rx.visit.BFSVisitor):
    """Records each vertex's hops from the source along the tree edges of the search."""

    def __init__(self, size: int, source: int) -> None:
        self.depth = np.full(size, UNREACHED, dtype=np.int64)
        self.depth[source] = 0

    def tree_edge(self, e: tuple[int, int, object]) -> None:
        """The depth of the target is one more than the source's."""
        self.depth[e[1]] = self.depth[e[0]] + 1


class RustworkxEngine:
    """The algorithms rustworkx ships, over a `PyDiGraph`."""

    name = "rustworkx"
    version = version("rustworkx")

    def __init__(self) -> None:
        self.algorithms: Mapping[Algorithm, Callable[[rx.PyDiGraph, Problem], np.ndarray]] = {
            Algorithm.BFS: self._run_bfs,
            Algorithm.SCC: lambda g, p: label_groups(rx.strongly_connected_components(g), p.size),
            Algorithm.WCC: lambda g, p: label_groups(rx.weakly_connected_components(g), p.size),
            Algorithm.SSSP: self._run_sssp,
            Algorithm.LAYERS: self._run_layers,
        }
        self.reasons: Mapping[Algorithm, str] = {
            Algorithm.CDLP: "no label propagation",
            Algorithm.PAGERANK: (
                "pagerank cannot stop at a fixed iteration count: it raises unconverged, "
                "or returns the vector before the last round"
            ),
            Algorithm.LOUVAIN: "no community detection",
            Algorithm.LCC: "no local clustering coefficient, only the global `transitivity`",
        }

    def _run_bfs(self, graph: rx.PyDiGraph, problem: Problem) -> np.ndarray:
        visitor = _Depth(problem.size, problem.origin)
        rx.digraph_bfs_search(graph, [problem.origin], visitor)
        return visitor.depth

    def _run_sssp(self, graph: rx.PyDiGraph, problem: Problem) -> np.ndarray:
        lengths = rx.dijkstra_shortest_path_lengths(graph, problem.origin, lambda weight: weight)
        distance = np.full(problem.size, np.inf)
        distance[list(lengths)] = list(lengths.values())
        distance[problem.origin] = 0.0
        return distance

    def _run_layers(self, graph: rx.PyDiGraph, problem: Problem) -> np.ndarray:
        components = rx.strongly_connected_components(graph)
        label = label_groups(components, problem.size)
        ### The condensation is built reversed: a generation is then the longest chain down to a sink.
        edges = np.unique(np.stack([label[problem.dst], label[problem.src]], axis=1), axis=0)
        dag = rx.PyDiGraph()
        dag.add_nodes_from(range(len(components)))
        dag.add_edges_from_no_data([(int(a), int(b)) for a, b in edges if a != b])
        return label_groups(rx.topological_generations(dag), len(components))[label]

    ############################################################

    ##### PUBLIC #####

    def build(self, problem: Problem) -> rx.PyDiGraph:
        """The graph of the problem; edges carry their weight when the dataset has one."""
        graph = rx.PyDiGraph()
        graph.add_nodes_from(range(problem.size))
        pairs = zip(problem.src.tolist(), problem.dst.tolist(), strict=True)
        (
            graph.add_edges_from_no_data(list(pairs))
            if problem.weights is None
            else graph.add_edges_from([(a, b, w) for (a, b), w in zip(pairs, problem.weights.tolist(), strict=True)])
        )
        return graph
