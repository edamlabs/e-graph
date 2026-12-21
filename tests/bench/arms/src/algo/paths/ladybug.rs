//! paths on ladybug: the statements it runs and the definition it computes.
//!
//! Ladybug, embedded: weighted shortest distance by the recursive relationship `* WSHORTEST(weight) 1..N`, `cost` of the path.
//! `N` is the node count, set on the connection that runs it. The recursive match leaves its source out of the rows
//! (the arm adds it at 0) and a vertex it cannot reach absent.

/// The ladybug statements of paths, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadybugPathsStatement {
    /// The flat tables.
    Sssp,
    /// The typed tables.
    SsspTyped,
}

impl LadybugPathsStatement {
    /// The statement text, its `{depth}` the most hops a path may take.
    #[must_use]
    pub fn text(self, depth: usize) -> String {
        let text = match self {
            Self::Sssp => {
                "MATCH (s:Node {id: $source})-[e:EDGE* WSHORTEST(weight) 1..{depth}]->(t:Node) \
                 RETURN t.id AS id, cost(e) AS value"
            }
            Self::SsspTyped => {
                "MATCH (s {scope: $scope, id: $source})-[e* WSHORTEST(weight) 1..{depth}]->(t) RETURN t.id AS id, cost(e) AS value"
            }
        };
        text.replace("{depth}", &depth.to_string())
    }
}
