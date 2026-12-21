//! traversal on ladybug: the statements it runs and the definition it computes.
//!
//! Ladybug, embedded: breadth-first depth by the recursive relationship `* SHORTEST 1..N`, the length of the shortest path.
//! `N` is the node count (the engine's default limit is 30), set on the connection that runs it. The recursive match leaves
//! its source out of the rows (the arm adds it at depth 0) and a vertex it cannot reach absent.

/// The ladybug statements of traversal, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadybugTraversalStatement {
    /// The flat tables: `Node` and `EDGE`.
    Bfs,
    /// The typed tables: every label and type, the nodes of `$scope`.
    BfsTyped,
}

impl LadybugTraversalStatement {
    /// The statement text, its `{depth}` the most hops a path may take.
    #[must_use]
    pub fn text(self, depth: usize) -> String {
        let text = match self {
            Self::Bfs => {
                "MATCH (s:Node {id: $source})-[e:EDGE* SHORTEST 1..{depth}]->(t:Node) \
                 RETURN t.id AS id, length(e) AS value"
            }
            Self::BfsTyped => {
                "MATCH (s {scope: $scope, id: $source})-[e* SHORTEST 1..{depth}]->(t) RETURN t.id AS id, length(e) AS value"
            }
        };
        text.replace("{depth}", &depth.to_string())
    }
}
