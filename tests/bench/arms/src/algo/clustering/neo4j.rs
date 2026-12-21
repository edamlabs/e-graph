//! clustering on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS 2026.11: `gds.localClusteringCoefficient` runs only on an undirected projection (the arm projects
//! `UNDIRECTED` for every `lcc`, `Algorithm::undirected`): `2·triangles / (d(d - 1))` over the undirected degree, 0
//! below degree 2. That is another definition than Graphalytics' directed LCC, so on a directed dataset the values
//! differ from the reference. Verified 2026-12-21 against the GDS docs and `LocalClusteringCoefficient.java` @ 2026.11.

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
