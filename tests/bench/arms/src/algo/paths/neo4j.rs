//! paths on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: weighted shortest distance, `gds.allShortestPaths.dijkstra` over the `weight` of each relationship.
//! The source is in the rows at 0; a vertex the source cannot reach is absent.

/// The neo4j statements of paths, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jPathsStatement {
    /// The flat projection.
    Sssp,
    /// The typed projection.
    SsspTyped,
}

impl Neo4jPathsStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Sssp => {
                "MATCH (s:Node {id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, \
                 {sourceNode: s, relationshipWeightProperty: 'weight', concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, totalCost AS value"
            }
            Self::SsspTyped => {
                "MATCH (s:EGraph {scope: $scope, id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, \
                 {sourceNode: s, relationshipWeightProperty: 'weight', concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, totalCost AS value"
            }
        }
    }
}
