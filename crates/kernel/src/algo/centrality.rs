//! Centrality: rank by link structure (`pagerank`, Graphalytics' definition).

use crate::algo::Digraph;

/// `PageRank` for exactly `iterations` rounds, as LDBC Graphalytics defines it: every node starts at `1/n`; each round
/// gives a node `(1 - damping)/n`, plus `damping` times the rank of each source split over that source's targets, plus
/// `damping/n` times the rank held by the nodes with no target (sinks), so the ranks always sum to one. No convergence
/// test: the round count is the contract. O(iterations · (V + E)).
#[must_use]
pub fn pagerank(graph: &Digraph, damping: f64, iterations: u32) -> Vec<f64> {
    let n = graph.out.len();
    if n == 0 {
        return Vec::new();
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a node count above 2^53 is not a graph anyone loads"
    )]
    let size = n as f64;
    let mut rank = vec![1.0 / size; n];
    for _ in 0..iterations {
        let sinks: f64 = (0..n).filter(|&v| graph.out[v].is_empty()).map(|v| rank[v]).sum();
        let base = (1.0 - damping) / size + damping * sinks / size;
        #[expect(
            clippy::cast_precision_loss,
            reason = "a degree above 2^53 is not a node anyone loads"
        )]
        let share: Vec<f64> = (0..n)
            .map(|u| graph.out[u].len())
            .zip(&rank)
            .map(|(degree, &r)| if degree == 0 { 0.0 } else { r / degree as f64 })
            .collect();
        rank = (0..n)
            .map(|v| base + damping * graph.inn[v].iter().map(|&u| share[u]).sum::<f64>())
            .collect();
    }
    rank
}
