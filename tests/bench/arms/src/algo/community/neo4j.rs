//! community on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: `gds.labelPropagation` is asynchronous (a vertex reads labels already updated in the same round),
//! not Graphalytics' synchronous CDLP, so its labels differ from the reference; `gds.louvain` (GDS 2026.11) is
//! unweighted modularity optimisation on an undirected projection (the statement names no weight property), defaults
//! `maxLevels` 10, `maxIterations` 10, `tolerance` 1e-4, final level only; its determinism under concurrency is
//! unverified. A community id is an arbitrary label: compare the partition, never the numbers. Verified 2026-12-21
//! against the GDS Louvain docs and `Louvain.java` @ 2026.11.

/// The neo4j statements of community, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jCommunityStatement {
    /// Label propagation for at most `maxIterations` rounds.
    Cdlp,
    /// Louvain over the undirected projection.
    Louvain,
}

impl Neo4jCommunityStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Cdlp => {
                "CALL gds.labelPropagation.stream($graph, {maxIterations: $iterations, concurrency: $threads}) \
                 YIELD nodeId, communityId RETURN gds.util.asNode(nodeId).id AS id, communityId AS value"
            }
            Self::Louvain => {
                "CALL gds.louvain.stream($graph, {concurrency: $threads}) YIELD nodeId, communityId \
                 RETURN gds.util.asNode(nodeId).id AS id, communityId AS value"
            }
        }
    }
}
