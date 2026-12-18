//! Where the engines live and which build the drivers are pinned to.

/// Neo4j Community with the GDS plugin, started by `make drivers-up`.
pub mod neo4j {
    pub const URI: &str = "127.0.0.1:45790";
    pub const USER: &str = "neo4j";
    pub const PASSWORD: &str = "egraphbench1";
    pub const DATABASE: &str = "neo4j";
    pub const CONTAINER: &str = "egraph-bench-neo4j";
    pub const IMAGE: &str = "neo4j:2026.11.0-community";
    /// The server version prefix the statements were measured against.
    pub const PINNED: &str = "2026.11";
    /// GDS Community caps every algorithm at four cores.
    pub const MAX_THREADS: usize = 4;
}

/// Memgraph with MAGE, started by `make drivers-up`.
pub mod memgraph {
    pub const URI: &str = "127.0.0.1:45792";
    pub const USER: &str = "";
    pub const PASSWORD: &str = "";
    pub const DATABASE: &str = "memgraph";
    pub const CONTAINER: &str = "egraph-bench-memgraph";
    pub const IMAGE: &str = "memgraph/memgraph-mage:3.15.0";
    pub const PINNED: &str = "3.15";
}

/// Ladybug, embedded: the crate pins the engine.
pub mod ladybug {
    pub const PINNED: &str = "0.23";
}

/// The name of the in-memory projection GDS builds for a run.
pub const PROJECTION: &str = "egraph";

/// Rows per request when loading over Bolt.
pub const BATCH: usize = 10_000;
