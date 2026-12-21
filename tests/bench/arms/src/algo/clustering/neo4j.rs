//! clustering on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: `gds.localClusteringCoefficient` over an undirected projection, whatever the dataset: the coefficient
//! of the neighbourhood of a vertex taken in either direction. That is another definition than Graphalytics' directed LCC,
//! so on a directed dataset the values differ from the reference.

/// The neo4j statements of clustering, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jClusteringStatement {
    /// Streamed local clustering coefficient.
    Lcc,
}

impl Neo4jClusteringStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Lcc => {
                "CALL gds.localClusteringCoefficient.stream($graph, {concurrency: $threads}) \
                 YIELD nodeId, localClusteringCoefficient \
                 RETURN gds.util.asNode(nodeId).id AS id, localClusteringCoefficient AS value"
            }
        }
    }
}
