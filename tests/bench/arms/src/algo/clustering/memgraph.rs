//! clustering on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph with MAGE: `nxalg.clustering`, `NetworkX` run in Python. On the stored directed edges it is Fagiolo's directed
//! clustering coefficient, not Graphalytics' directed LCC, so on a directed dataset the values differ from the reference.

/// The memgraph statements of clustering, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphClusteringStatement {
    /// `NetworkX`'s clustering coefficient of each vertex.
    Lcc,
}

impl MemgraphClusteringStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Lcc => "CALL nxalg.clustering() YIELD node, clustering RETURN node.id AS id, clustering AS value",
        }
    }
}
