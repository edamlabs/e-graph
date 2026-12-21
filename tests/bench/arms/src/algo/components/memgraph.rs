//! components on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph with MAGE: `weakly_connected_components.get` for weak components; MAGE has no native strongly connected
//! components, so SCC is `nxalg.strongly_connected_components`, `NetworkX` run in Python (9 s on 100k vertices / 600k edges),
//! whose list index of each component is its id. The ids are arbitrary labels: compare the partition, never the numbers.

/// The memgraph statements of components, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphComponentsStatement {
    /// Weakly connected components.
    Wcc,
    /// Strongly connected components, the `NetworkX`-backed module: its components come as lists of nodes.
    Scc,
}

impl MemgraphComponentsStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Wcc => {
                "CALL weakly_connected_components.get() YIELD node, component_id \
                 RETURN node.id AS id, component_id AS value"
            }
            Self::Scc => {
                "CALL nxalg.strongly_connected_components() YIELD components \
                 UNWIND range(0, size(components) - 1) AS component \
                 UNWIND components[component] AS member RETURN member.id AS id, component AS value"
            }
        }
    }
}
