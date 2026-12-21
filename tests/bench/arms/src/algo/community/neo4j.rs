//! community on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: `gds.labelPropagation` is asynchronous (a vertex reads labels already updated in the same round),
//! not Graphalytics' synchronous CDLP, so its labels differ from the reference; `gds.louvain` is modularity optimisation
//! on an undirected projection. A community id is an arbitrary label: compare the partition, never the numbers.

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
