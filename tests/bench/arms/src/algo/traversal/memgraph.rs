//! traversal on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph: breadth-first depth by the `*BFS` expansion, the length of the path to each vertex it reaches.
//! The expansion leaves its source out of the rows (the arm adds it at depth 0) and a vertex it cannot reach absent.

/// The memgraph statements of traversal, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphTraversalStatement {
    /// The flat store: `Node` vertices.
    Bfs,
    /// The typed store: `EGraph` nodes of `$scope`.
    BfsTyped,
}

impl MemgraphTraversalStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Bfs => "MATCH p = (s:Node {id: $source})-[*BFS]->(t:Node) RETURN t.id AS id, size(p) AS value",
            Self::BfsTyped => {
                "MATCH p = (s:EGraph {scope: $scope, id: $source})-[*BFS]->(t) RETURN t.id AS id, size(p) AS value"
            }
        }
    }
}
