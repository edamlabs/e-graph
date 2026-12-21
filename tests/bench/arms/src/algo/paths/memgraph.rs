//! paths on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph: weighted shortest distance by `*WSHORTEST (r, n | r.weight)`, the total weight of the path.
//! The expansion leaves its source out of the rows (the arm adds it at 0) and a vertex it cannot reach absent.

/// The memgraph statements of paths, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphPathsStatement {
    /// The flat store.
    Sssp,
    /// The typed store.
    SsspTyped,
}

impl MemgraphPathsStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Sssp => {
                "MATCH (s:Node {id: $source})-[r:EDGE *WSHORTEST (r, n | r.weight) total]->(t:Node) \
                 RETURN t.id AS id, total AS value"
            }
            Self::SsspTyped => {
                "MATCH (s:EGraph {scope: $scope, id: $source})-[r *WSHORTEST (r, n | r.weight) total]->(t) \
                 RETURN t.id AS id, total AS value"
            }
        }
    }
}
