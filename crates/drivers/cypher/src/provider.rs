//! The three engines behind one door: open one, load a graph, read it back, run an algorithm.

use std::collections::BTreeSet;
use std::path::Path;

use egraph_core::model::graph::Graph;
use egraph_naming::Scope;
use egraph_naming::retrieve::{Answer, Retrieve};

use crate::counts::Counts;
use crate::error::{Error, Result};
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
        Self::open_at(engine, None, dialect, threads, mapping).await
    }

    /// [`Self::open`] with a server of the pinned image answering at `uri` (`host:port`) instead of the default port:
    /// a throwaway container. Ladybug is in process and has no address.
    ///
    /// # Errors
    /// The engine does not answer or is another version than the statements were measured against.
    pub async fn open_at(
        engine: Engine,
        uri: Option<&str>,
        dialect: Dialect,
        threads: usize,
        mapping: Mapping,
    ) -> Result<Self> {
        match (engine, uri) {
            (Engine::Neo4j, None) => Neo4jDriver::connect(dialect, mapping).await.map(Self::Neo4j),
            (Engine::Neo4j, Some(uri)) => Neo4jDriver::connect_at(uri, dialect, mapping).await.map(Self::Neo4j),
            (Engine::Memgraph, None) => MemgraphDriver::connect(mapping).await.map(Self::Memgraph),
            (Engine::Memgraph, Some(uri)) => MemgraphDriver::connect_at(uri, mapping).await.map(Self::Memgraph),
            (Engine::Ladybug, _) => LadybugDriver::open(threads, mapping).map(Self::Ladybug),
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
    #[cfg(feature = "raw")]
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

    /// Loads the graph by the engine's own importer, staging its files in `dir`: Memgraph's `LOAD CSV` (the server must
    /// see `dir` at that same path) and Ladybug's `COPY`, which is its only path. Neo4j's importer builds a whole database
    /// with the server stopped, so a connected driver cannot run it: stage with [`crate::native::neo4j::stage`], import
    /// offline, start the server and call [`Neo4jDriver::index`].
    ///
    /// # Errors
    /// The engine is Neo4j, the files cannot be staged, or the engine refuses a statement.
    pub async fn import(&self, graph: &Graph, dir: &Path) -> Result<()> {
        match self {
            Self::Neo4j(_) => Err(Error::Offline(
                "stage the files, run neo4j-admin with the server stopped, start it, then index",
            )),
            Self::Memgraph(driver) => driver.import(graph, dir).await,
            Self::Ladybug(driver) => driver.load(graph),
        }
    }

    /// How many nodes of each label and edges of each type `like` names the scope holds: what an import is checked
    /// against when the graph is too large to read back.
    ///
    /// # Errors
    /// The mapping is flat or has no scope, or the engine refuses a statement.
    pub async fn counts(&self, like: &Counts) -> Result<Counts> {
        match self {
            Self::Neo4j(driver) => driver.counts(like).await,
            Self::Memgraph(driver) => driver.counts(like).await,
            Self::Ladybug(driver) => driver.counts(like),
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

    /// The answer to a retrieval request, read inside the mapping's scope: a lookup, neighbours, a labelled pattern, a
    /// shortest path or a subgraph, each as a typed answer. The basic retrieval that shows what an ingest wrote.
    ///
    /// # Errors
    /// The mapping is flat or has no scope, a label or type has no name, or the engine refuses a statement.
    pub async fn retrieve(&self, request: &Retrieve) -> Result<Answer> {
        match self {
            Self::Neo4j(driver) => driver.retrieve(request).await,
            Self::Memgraph(driver) => driver.retrieve(request).await,
            Self::Ladybug(driver) => driver.retrieve(request).await,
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
