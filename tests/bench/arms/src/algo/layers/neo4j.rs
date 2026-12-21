//! layers on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: the layer of a vertex is the length of the longest path from a source of a DAG down to it,
//! `gds.dag.longestPath` and the largest `totalCost` per target. It is defined on a DAG only: GDS drops the vertices
//! that lie on a cycle, so on a graph that is not acyclic the output holds fewer vertices than the dataset.

/// The neo4j statements of layers, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jLayersStatement {
    /// Longest path from any source of a DAG: the layer index of each vertex.
    Layers,
}

impl Neo4jLayersStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Layers => {
                "CALL gds.dag.longestPath.stream($graph, {concurrency: $threads}) YIELD targetNode, totalCost \
                 RETURN gds.util.asNode(targetNode).id AS id, toInteger(max(totalCost)) AS value"
            }
        }
    }
}
