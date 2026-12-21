//! Paths: lightest routes between nodes (`sssp`, Graphalytics' single-source shortest paths).

use petgraph::algo::dijkstra;
use petgraph::graph::{DiGraph, NodeIndex};

use crate::algo::Digraph;

/// The lightest distance from `source` to every node, summing `weight(from, to)` along the edges — weights finite and
/// never negative, as LDBC Graphalytics requires; `f64::INFINITY` where no path reaches. Dijkstra (petgraph) with a
/// binary heap: O((V + E) log V).
#[must_use]
pub fn sssp(graph: &Digraph, weight: impl Fn(usize, usize) -> f64, source: usize) -> Vec<f64> {
    let n = graph.out.len();
    let mut digraph: DiGraph<(), f64> = DiGraph::with_capacity(n, 0);
    (0..n).for_each(|_| {
        digraph.add_node(());
    });
    for (a, targets) in graph.out.iter().enumerate() {
        for &b in targets {
            digraph.add_edge(NodeIndex::new(a), NodeIndex::new(b), weight(a, b));
        }
    }
    let found = dijkstra(&digraph, NodeIndex::new(source), None, |edge| *edge.weight());
    (0..n)
        .map(|v| found.get(&NodeIndex::new(v)).copied().unwrap_or(f64::INFINITY))
        .collect()
}
