//! The three engines behind one door: open one, load a graph, read it back, retrieve from it.

use std::collections::BTreeSet;
use std::path::Path;

use kernel::model::graph::Graph;
use port::driver::Driver;
use port::retrieve::{Answer, Retrieve};
use port::scope::Scope;

use crate::bank::server;
use crate::engine::ladybug::LadybugDriver;
use crate::engine::memgraph::MemgraphDriver;
use crate::engine::neo4j::Neo4jDriver;
use crate::error::{Error, Result};
use crate::ingest::counts::Counts;
use crate::mapping::Mapping;
use crate::model::{Dialect, Engine, Login};
#[cfg(feature = "raw")]
use crate::raw::{Cell, Row};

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
        Self::open_at(engine, None, None, dialect, threads, mapping).await
    }

    /// [`Self::open`] with a server of the pinned version answering at `uri` (`host:port`) instead of the default port,
    /// opened as `login` (the test login when absent). Ladybug is in process and has neither.
    ///
    /// # Errors
    /// The engine does not answer, refuses the login, or is another version than the statements were measured against.
    pub async fn open_at(
        engine: Engine,
        uri: Option<&str>,
        login: Option<Login<'_>>,
        dialect: Dialect,
        threads: usize,
        mapping: Mapping,
    ) -> Result<Self> {
        match (engine, uri) {
            (Engine::Neo4j, uri) => Neo4jDriver::connect_at(uri.unwrap_or(server::neo4j::URI), login, dialect, mapping)
                .await
                .map(Self::Neo4j),
            (Engine::Memgraph, uri) => MemgraphDriver::connect_at(uri.unwrap_or(server::memgraph::URI), login, mapping)
                .await
                .map(Self::Memgraph),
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

    /// A statement of the user's own after the ones it needs first, its rows typed by column name: how the bench
    /// runs on a store what no driver does.
    ///
    /// # Errors
    /// The engine refuses a statement, or a cell is not null, an integer, a float or text.
    #[cfg(feature = "raw")]
    pub async fn rows(&self, before: &[&str], text: &str, params: &[(&str, Cell)]) -> Result<Vec<Row>> {
        match self {
            Self::Neo4j(driver) => driver.raw(before, text, params).await,
            Self::Memgraph(driver) => driver.raw(before, text, params).await,
            Self::Ladybug(driver) => driver.raw(before, text, params),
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
    /// with the server stopped, so a connected driver cannot run it: stage with [`crate::ingest::native::neo4j::stage`], import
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
}

impl Driver for Provider {
    type Error = Error;

    async fn ingest(&mut self, graph: &Graph) -> Result<()> {
        self.load(graph).await
    }

    async fn retrieve(&self, request: &Retrieve) -> Result<Answer> {
        Self::retrieve(self, request).await
    }
}

#[cfg(test)]
mod tests;
