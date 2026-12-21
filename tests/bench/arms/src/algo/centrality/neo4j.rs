//! centrality on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: `gds.pageRank` for `maxIterations` rounds at tolerance 0, the damping factor of the dataset.
//! The scores are unnormalised (the six-vertex fixture sums to about 5) and a dangling vertex's rank is not redistributed:
//! it is Graphalytics' `PageRank` in its shape, not in its values. Compare ranks, never the numbers.

/// The neo4j statements of centrality, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jCentralityStatement {
    /// Streamed `PageRank`.
    Pagerank,
}

impl Neo4jCentralityStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Pagerank => {
                "CALL gds.pageRank.stream($graph, {maxIterations: $iterations, dampingFactor: $damping, \
                 tolerance: 0.0, concurrency: $threads}) YIELD nodeId, score \
                 RETURN gds.util.asNode(nodeId).id AS id, score AS value"
            }
        }
    }
}
