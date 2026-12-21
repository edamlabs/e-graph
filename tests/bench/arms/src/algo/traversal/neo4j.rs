//! traversal on neo4j: the statements it runs and the definition it computes.
//!
//! Neo4j with GDS: breadth-first depth as the unweighted single-source shortest path.
//! `gds.bfs.stream` returns the visit order, not depths, so the depth is `gds.allShortestPaths.dijkstra` without a weight:
//! the hop count from the source, the source itself at 0, a vertex the source cannot reach absent from the rows.

/// The neo4j statements of traversal, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jTraversalStatement {
    /// The flat projection: one `Node` label, one `EDGE` type.
    Bfs,
    /// The typed projection: every label and type of the scope, `EGraph` nodes of `$scope`.
    BfsTyped,
}

impl Neo4jTraversalStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Bfs => {
                "MATCH (s:Node {id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, {sourceNode: s, concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, toInteger(totalCost) AS value"
            }
            Self::BfsTyped => {
                "MATCH (s:EGraph {scope: $scope, id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, {sourceNode: s, concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, toInteger(totalCost) AS value"
            }
        }
    }
}
