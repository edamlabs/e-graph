//! The graph algorithms, the mathematical engine of every system here, over nodes numbered `0..n`: one public module per
//! category, one free function per algorithm, so a call names where it hangs (`algo::components::scc(&graph)`). The
//! bench arms (`tests/bench/arms/src/algo/`) keep the same categories for each engine's own algorithms. A domain
//! numbers its nodes in the order it wants results sorted by.

pub mod centrality;
pub mod clustering;
pub mod community;
pub mod components;
pub mod layers;
pub mod paths;
pub mod traversal;

mod digraph;

pub use components::Components;
pub use digraph::Digraph;

/// The families an algorithm belongs to, the same on every side: the core, the drivers' engines, the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Traversal,
    Paths,
    Components,
    Layers,
    Centrality,
    Community,
    Clustering,
}

impl Category {
    /// Every category, in the order above.
    pub const ALL: [Self; 7] = [
        Self::Traversal,
        Self::Paths,
        Self::Components,
        Self::Layers,
        Self::Centrality,
        Self::Community,
        Self::Clustering,
    ];

    /// Its module name, on every side.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Traversal => "traversal",
            Self::Paths => "paths",
            Self::Components => "components",
            Self::Layers => "layers",
            Self::Centrality => "centrality",
            Self::Community => "community",
            Self::Clustering => "clustering",
        }
    }
}

/// The algorithms of the bench contract (LDBC Graphalytics, plus `layers`), whichever system runs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Algorithm {
    Bfs,
    Scc,
    Wcc,
    Pagerank,
    Cdlp,
    Louvain,
    Layers,
    Sssp,
    Lcc,
}

impl Algorithm {
    /// Every algorithm, in the order above.
    pub const ALL: [Self; 9] = [
        Self::Bfs,
        Self::Scc,
        Self::Wcc,
        Self::Pagerank,
        Self::Cdlp,
        Self::Louvain,
        Self::Layers,
        Self::Sssp,
        Self::Lcc,
    ];

    /// Its name, as a result file and a command line carry it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bfs => "bfs",
            Self::Scc => "scc",
            Self::Wcc => "wcc",
            Self::Pagerank => "pagerank",
            Self::Cdlp => "cdlp",
            Self::Louvain => "louvain",
            Self::Layers => "layers",
            Self::Sssp => "sssp",
            Self::Lcc => "lcc",
        }
    }

    /// The category it hangs from.
    #[must_use]
    pub const fn category(self) -> Category {
        match self {
            Self::Bfs => Category::Traversal,
            Self::Sssp => Category::Paths,
            Self::Scc | Self::Wcc => Category::Components,
            Self::Layers => Category::Layers,
            Self::Pagerank => Category::Centrality,
            Self::Cdlp | Self::Louvain => Category::Community,
            Self::Lcc => Category::Clustering,
        }
    }

    /// Whether the value is a real number, not an integer.
    #[must_use]
    pub const fn real(self) -> bool {
        matches!(self, Self::Pagerank | Self::Sssp | Self::Lcc)
    }

    /// Whether the algorithm starts from one vertex.
    #[must_use]
    pub const fn rooted(self) -> bool {
        matches!(self, Self::Bfs | Self::Sssp)
    }

    /// Whether the algorithm is defined on the undirected graph only.
    #[must_use]
    pub const fn undirected(self) -> bool {
        matches!(self, Self::Louvain | Self::Lcc)
    }
}

impl std::fmt::Display for Algorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for Algorithm {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|a| a.name() == text)
            .ok_or_else(|| format!("unknown algorithm `{text}`"))
    }
}

#[cfg(test)]
mod tests;
