//! community on memgraph: the statements it runs and the definition it computes.
//!
//! Memgraph with MAGE 3.15: `community_detection.get`, Louvain modularity optimisation over the `weight` property of the
//! stored edges (the arm loads an undirected dataset both ways), run by Grappolo in parallel (OpenMP, half the cores by
//! default): its determinism across runs is unverified. An isolated vertex is labelled -1. MAGE has no label
//! propagation. A community id is an arbitrary label: compare the partition, never the numbers. Verified 2026-12-21
//! against the MAGE docs and `community_detection_module.cpp` on main.

/// The memgraph statements of community, by what they compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphCommunityStatement {
    /// Louvain over the stored graph.
    Louvain,
}

impl MemgraphCommunityStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Louvain => {
                "CALL community_detection.get('weight', false, 100000, 0.000001, 0.01, $threads) \
                 YIELD node, community_id RETURN node.id AS id, community_id AS value"
            }
        }
    }
}
