//! components on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: `gds.wcc` and `gds.scc`, one component id per vertex, over the projection as the dataset is directed
//! (`NATURAL`) or not (`UNDIRECTED`). The ids are arbitrary labels: compare the partition, never the numbers.

/// The neo4j statements of components, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jComponentsStatement {
    /// Weakly connected components.
    Wcc,
    /// Strongly connected components.
    Scc,
}

impl Neo4jComponentsStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Wcc => {
                "CALL gds.wcc.stream($graph, {concurrency: $threads}) YIELD nodeId, componentId \
                 RETURN gds.util.asNode(nodeId).id AS id, componentId AS value"
            }
            Self::Scc => {
                "CALL gds.scc.stream($graph, {concurrency: $threads}) YIELD nodeId, componentId \
                 RETURN gds.util.asNode(nodeId).id AS id, componentId AS value"
            }
        }
    }
}
