"""NetworkX: the pure-Python reference that most GraphRAG frameworks reach for."""

from collections.abc import Callable, Mapping
from importlib.metadata import version
from typing import Final

import networkx as nx
import numpy as np

from ebench.contract import Algorithm, Unsupported
from ebench.ops.label import label_groups
from ebench.problem import Problem

UNREACHED: Final = np.iinfo(np.int64).max
### One round per call: nx raises when it stops at `max_iter` unconverged, so a huge tolerance stops it after one.
ONE_ROUND: Final = 1e300


class NetworkxEngine:
    """The algorithms networkx ships, over a `DiGraph`."""

    name = "networkx"
    version = version("networkx")

    def __init__(self) -> None:
        self.algorithms: Mapping[Algorithm, Callable[[nx.DiGraph, Problem], np.ndarray]] = {
            Algorithm.BFS: self._run_bfs,
            Algorithm.SCC: lambda g, p: label_groups(nx.strongly_connected_components(g), p.size),
            Algorithm.WCC: lambda g, p: label_groups(nx.weakly_connected_components(g), p.size),
            Algorithm.PAGERANK: self._run_pagerank,
            Algorithm.SSSP: self._run_sssp,
            Algorithm.LAYERS: self._run_layers,
            Algorithm.LOUVAIN: lambda g, p: label_groups(
                nx.community.louvain_communities(g.to_undirected(), seed=1), p.size
            ),
            Algorithm.LCC: self._run_lcc,
        }
        self.reasons: Mapping[Algorithm, str] = {
            Algorithm.CDLP: ("its label propagations are not Graphalytics' synchronous CDLP"),
        }

    def _run_bfs(self, graph: nx.DiGraph, problem: Problem) -> np.ndarray:
        reached = nx.single_source_shortest_path_length(graph, problem.origin)
        depth = np.full(problem.size, UNREACHED, dtype=np.int64)
        depth[list(reached)] = list(reached.values())
        return depth

    def _run_pagerank(self, graph: nx.DiGraph, problem: Problem) -> np.ndarray:
        start = None
        for _ in range(problem.iterations):
            rank = nx.pagerank(graph, alpha=problem.damping, max_iter=1, tol=ONE_ROUND, nstart=start, weight=None)
            start = rank
        return np.fromiter((rank[i] for i in range(problem.size)), dtype=np.float64, count=problem.size)

    def _run_sssp(self, graph: nx.DiGraph, problem: Problem) -> np.ndarray:
        lengths = nx.single_source_dijkstra_path_length(graph, problem.origin, weight="weight")
        distance = np.full(problem.size, np.inf)
        distance[list(lengths)] = list(lengths.values())
        return distance

    def _run_layers(self, graph: nx.DiGraph, problem: Problem) -> np.ndarray:
        condensed = nx.condensation(graph)
        mapping = condensed.graph["mapping"]
        ### Reversed, a generation is the longest chain down to a sink.
        height = label_groups(nx.topological_generations(condensed.reverse(copy=False)), len(condensed))
        return height[np.fromiter((mapping[i] for i in range(problem.size)), dtype=np.int64, count=problem.size)]

    def _run_lcc(self, graph: nx.DiGraph, problem: Problem) -> np.ndarray:
        if problem.directed:
            raise Unsupported(
                "nx.clustering on a directed graph is Fagiolo's coefficient, not Graphalytics' directed LCC"
            )
        coefficient = nx.clustering(graph)
        return np.fromiter((coefficient[i] for i in range(problem.size)), dtype=np.float64, count=problem.size)

    ############################################################

    ##### PUBLIC #####

    def build(self, problem: Problem) -> nx.DiGraph:
        """The graph of the problem; edges carry their weight when the dataset has one."""
        graph = nx.DiGraph()
        graph.add_nodes_from(range(problem.size))
        pairs = zip(problem.src.tolist(), problem.dst.tolist(), strict=True)
        (
            graph.add_edges_from(pairs)
            if problem.weights is None
            else graph.add_weighted_edges_from(
                (a, b, w) for (a, b), w in zip(pairs, problem.weights.tolist(), strict=True)
            )
        )
        return graph
