//! The three engines behind one door: open one, load a graph, read it back, run an algorithm.

use std::collections::BTreeSet;

use egraph_core::model::graph::Graph;
use egraph_naming::Scope;

use crate::error::Result;
use crate::ladybug::LadybugDriver;
use crate::mapping::Mapping;
use crate::memgraph::MemgraphDriver;
use crate::model::{Algorithm, Dialect, Engine, Params, Run};
use crate::neo4j::Neo4jDriver;

/// An open engine.
pub enum Provider {
    Neo4j(Neo4jDriver),
    Memgraph(MemgraphDriver),
    Ladybug(LadybugDriver),
}

impl Provider {
    /// Opens the engine: a probe of its version is the first thing it answers.
    ///
    /// # Errors
    /// The engine does not answer or is another version than the statements were measured against.
    pub async fn open(engine: Engine, dialect: Dialect, threads: usize, mapping: Mapping) -> Result<Self> {
        match engine {
            Engine::Neo4j => Neo4jDriver::connect(dialect, mapping).await.map(Self::Neo4j),
            Engine::Memgraph => MemgraphDriver::connect(mapping).await.map(Self::Memgraph),
            Engine::Ladybug => LadybugDriver::open(threads, mapping).map(Self::Ladybug),
        }
    }

    /// Which engine this is.
    #[must_use]
    pub const fn engine(&self) -> Engine {
        match self {
            Self::Neo4j(_) => Engine::Neo4j,
            Self::Memgraph(_) => Engine::Memgraph,
            Self::Ladybug(_) => Engine::Ladybug,
        }
    }

    /// The engine's version as it reported it.
    #[must_use]
    pub fn version(&self) -> &str {
        match self {
            Self::Neo4j(driver) => driver.version(),
            Self::Memgraph(driver) => driver.version(),
            Self::Ladybug(driver) => driver.version(),
        }
    }

    /// The same store under another scope: what one scope ingests, another leaves alone.
    #[must_use]
    pub fn scoped(&self, scope: Scope) -> Self {
        match self {
            Self::Neo4j(driver) => Self::Neo4j(driver.scoped(scope)),
            Self::Memgraph(driver) => Self::Memgraph(driver.scoped(scope)),
            Self::Ladybug(driver) => Self::Ladybug(driver.scoped(scope)),
        }
    }

    /// A statement of the user's own on the store, the first column of each row as text: the user's data lives beside
    /// what e-graph imported, and this is how a test stands where the user stands.
    ///
    /// # Errors
    /// The engine refuses it, or the first column is not text (the servers read the column named `value`).
    pub async fn query(&self, text: &str) -> Result<BTreeSet<String>> {
        match self {
            Self::Neo4j(driver) => driver.query(text).await,
            Self::Memgraph(driver) => driver.query(text).await,
            Self::Ladybug(driver) => driver.query(text),
        }
    }

    /// Whether the engine runs the algorithm natively.
    #[must_use]
    pub const fn supports(engine: Engine, algorithm: Algorithm) -> bool {
        match engine {
            Engine::Neo4j => true,
            Engine::Memgraph => MemgraphDriver::supports(algorithm),
            Engine::Ladybug => LadybugDriver::supports(algorithm),
        }
    }

    /// Loads the graph by the engine's bulk path.
    ///
    /// # Errors
    /// The engine refuses a statement.
    pub async fn load(&self, graph: &Graph) -> Result<()> {
        match self {
            Self::Neo4j(driver) => driver.load(graph).await,
            Self::Memgraph(driver) => driver.load(graph).await,
            Self::Ladybug(driver) => driver.load(graph),
        }
    }

    /// Reads back the graph the engine holds.
    ///
    /// # Errors
    /// The engine refuses a statement.
    pub async fn read(&self) -> Result<Graph> {
        match self {
            Self::Neo4j(driver) => driver.read().await,
            Self::Memgraph(driver) => driver.read().await,
            Self::Ladybug(driver) => driver.read(),
        }
    }

    /// The pairs of ids joined by an edge of a type between nodes of two labels, as the document names them: the
    /// basic retrieval that shows what an ingest wrote.
    ///
    /// # Errors
    /// The mapping is flat, a label has no name, or the engine refuses the statement.
    pub async fn linked(&self, from: &str, kind: &str, to: &str) -> Result<BTreeSet<(String, String)>> {
        match self {
            Self::Neo4j(driver) => driver.linked(from, kind, to).await,
            Self::Memgraph(driver) => driver.linked(from, kind, to).await,
            Self::Ladybug(driver) => driver.linked(from, kind, to),
        }
    }

    /// Runs the algorithm, returning vertex to value.
    ///
    /// # Errors
    /// The engine has no such algorithm, or refuses a statement.
    pub async fn run(&self, algorithm: Algorithm, params: &Params) -> Result<Run> {
        match self {
            Self::Neo4j(driver) => driver.run(algorithm, params).await,
            Self::Memgraph(driver) => driver.run(algorithm, params).await,
            Self::Ladybug(driver) => driver.run(algorithm, params),
        }
    }
}
