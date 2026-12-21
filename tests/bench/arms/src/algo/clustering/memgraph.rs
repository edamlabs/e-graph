//! clustering on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph with MAGE 3.15: `nxalg.clustering`, `NetworkX`'s `clustering` run in Python on a `DiGraph` of the stored
//! edges: Fagiolo's (2007) directed clustering coefficient, 0 below degree 2 — not Graphalytics' directed LCC, so on a
//! directed dataset the values differ from the reference. Verified 2026-12-21 against `nxalg.py` and `NetworkX`'s
//! `cluster.py` on their main branches; the versions bundled in the 3.15 image are unverified.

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
