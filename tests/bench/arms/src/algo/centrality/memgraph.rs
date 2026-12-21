//! centrality on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph with MAGE: `pagerank.get(max_iterations, damping, stop_epsilon 0, threads)`. The scores are normalised,
//! they sum to 1 (GDS's do not): compare ranks, never the numbers.

/// The memgraph statements of centrality, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphCentralityStatement {
    /// `PageRank` over the stored graph.
    Pagerank,
}

impl MemgraphCentralityStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Pagerank => {
                "CALL pagerank.get($iterations, $damping, 0.0, $threads) YIELD node, rank \
                 RETURN node.id AS id, rank AS value"
            }
        }
    }
}
