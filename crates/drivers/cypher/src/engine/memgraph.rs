//! Memgraph: Bolt for the data.

use std::collections::BTreeSet;
use std::path::Path;

use kernel::model::graph::Graph;
use neo4rs::BoltType;
use port::mode::Mode;

use crate::bank::memgraph::MemgraphStatement;
use crate::bank::row::param;
use crate::bank::server::{self, BATCH};
use crate::bank::typed::{Slot, TypedStatement};
use crate::engine::bolt::{self, Bolt, Endpoint};
use crate::error::Result;
use crate::ingest::counts::Counts;
use crate::ingest::flat;
use crate::ingest::native;
use crate::mapping::Mapping;
use crate::model::{Engine, Login};
#[cfg(feature = "raw")]
use crate::raw::{Cell, Row};
use port::scope::Scope;

fn endpoint<'a>(uri: &'a str, login: Option<Login<'a>>) -> Endpoint<'a> {
    let login = login.unwrap_or(Login {
        user: server::memgraph::USER,
        password: server::memgraph::PASSWORD,
    });
    Endpoint {
        uri,
        user: login.user,
        password: login.password,
        database: server::memgraph::DATABASE,
    }
}

/// The Memgraph provider.
#[derive(Clone)]
pub struct MemgraphDriver {
    pub(crate) bolt: Bolt,
    pub(crate) mapping: Mapping,
    version: String,
}

impl MemgraphDriver {
    /// Connects and checks the server is the version the statements were measured against.
    ///
    /// # Errors
    /// The server does not answer, or is another version.
    pub async fn connect(mapping: Mapping) -> Result<Self> {
        Self::connect_at(server::memgraph::URI, None, mapping).await
    }

    /// Connects like `connect` to a server of the pinned version answering at `uri`, as `login` or the test login.
    ///
    /// # Errors
    /// The server does not answer, refuses the login, or is another version.
    pub async fn connect_at(uri: &str, login: Option<Login<'_>>, mapping: Mapping) -> Result<Self> {
        let bolt = Bolt::connect(endpoint(uri, login)).await?;
        let version = bolt.version(MemgraphStatement::Version.text()).await?;
        bolt::pinned(Engine::Memgraph, &version, server::memgraph::PINNED)?;
        Ok(Self { bolt, mapping, version })
    }

    /// The server's version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The same server, another scope.
    #[must_use]
    pub fn scoped(&self, scope: Scope) -> Self {
        Self {
            mapping: Mapping {
                scope: Some(scope),
                ..self.mapping.clone()
            },
            ..self.clone()
        }
    }

    /// A statement of the user's own, its first column `value` read as text.
    ///
    /// # Errors
    /// The server refuses it, or a row has no text `value`.
    #[cfg(feature = "raw")]
    pub async fn query(&self, text: &str) -> Result<BTreeSet<String>> {
        bolt::values(&self.bolt.rows(text, Vec::new()).await?)
    }

    /// A statement of the user's own after the ones it needs first, its rows typed by column name.
    ///
    /// # Errors
    /// The server refuses a statement, or a cell is not null, an integer, a float or text.
    #[cfg(feature = "raw")]
    pub async fn raw(&self, before: &[&str], text: &str, params: &[(&str, Cell)]) -> Result<Vec<Row>> {
        self.bolt.raw(before, text, params).await
    }

    fn scope_param(&self) -> Result<Vec<(&'static str, BoltType)>> {
        Ok(vec![(param::SCOPE, BoltType::from(self.mapping.scope()?.as_str()))])
    }

    /// Replaces what the server holds with the graph: nodes, an index on their id, then edges, in batches.
    /// Typed, one batched statement per label and per type with its end labels, each label indexed on `id`.
    ///
    /// # Errors
    /// The server refuses a statement, or the mapping cannot name the graph's labels.
    pub async fn load(&self, graph: &Graph) -> Result<()> {
        match self.mapping.mode {
            Mode::Flat => self.load_flat(graph).await,
            Mode::Typed => self.load_typed(graph).await,
        }
    }

    /// Replaces the scope's graph by `LOAD CSV`, the server's own importer: the files are staged in `dir`, which the
    /// server must see at that same path, and read by one statement per label and per group of edges. The load runs
    /// in the analytical storage mode Memgraph documents for imports and puts the transactional one back, then the
    /// scope's uniqueness constraint, so the store is left as a Bolt load leaves it.
    ///
    /// # Errors
    /// The mapping is flat or has no scope, a file cannot be staged, or the server refuses a statement.
    pub async fn import(&self, graph: &Graph, dir: &Path) -> Result<()> {
        self.load_staged(&native::memgraph::stage(&self.mapping, graph, dir)?)
            .await
    }

    /// [`Self::import`] of files already staged by [`crate::ingest::native::memgraph::stage`]: the load alone, so the staging can be
    /// timed apart.
    ///
    /// # Errors
    /// The server refuses a statement.
    pub async fn load_staged(&self, staged: &native::memgraph::Staged) -> Result<()> {
        for statement in [MemgraphStatement::DropIndexTyped, MemgraphStatement::CreateIndexTyped] {
            self.bolt.run(statement.text(), Vec::new()).await.ok();
        }
        self.bolt
            .run(MemgraphStatement::StorageAnalytical.text(), Vec::new())
            .await?;
        let loaded = self.import_files(staged).await;
        self.bolt
            .run(MemgraphStatement::StorageTransactional.text(), Vec::new())
            .await?;
        loaded?;
        self.bolt
            .run(MemgraphStatement::ConstraintScope.text(), Vec::new())
            .await
            .ok();
        Ok(())
    }

    async fn import_files(&self, staged: &native::memgraph::Staged) -> Result<()> {
        self.bolt
            .run(MemgraphStatement::ClearScopeEdges.text(), self.scope_param()?)
            .await?;
        self.bolt
            .run(MemgraphStatement::ClearScopeNodes.text(), self.scope_param()?)
            .await?;
        for (label, path) in &staged.nodes {
            let text = MemgraphStatement::LoadNodesCsv.from_file(&[(Slot::Label, label)], path);
            self.bolt.run(&text, self.scope_param()?).await?;
        }
        for file in &staged.edges {
            let slots = [(Slot::From, &file.from), (Slot::To, &file.to), (Slot::Type, &file.kind)];
            let text = MemgraphStatement::LoadEdgesCsv.from_file(&slots, &file.path);
            self.bolt.run(&text, self.scope_param()?).await?;
        }
        Ok(())
    }

    /// How many nodes of each label and edges of each type `like` names the scope holds.
    ///
    /// # Errors
    /// The mapping has no scope, or the server refuses a statement.
    pub async fn counts(&self, like: &Counts) -> Result<Counts> {
        self.bolt.counts(like, self.mapping.scope()?).await
    }

    async fn load_typed(&self, graph: &Graph) -> Result<()> {
        let cut = self.mapping.cut(graph)?;
        // ### An index or a constraint that exists already is not an error.
        for statement in [
            MemgraphStatement::DropIndexTyped,
            MemgraphStatement::CreateIndexTyped,
            MemgraphStatement::ConstraintScope,
        ] {
            self.bolt.run(statement.text(), Vec::new()).await.ok();
        }
        self.bolt
            .run(MemgraphStatement::ClearScopeEdges.text(), self.scope_param()?)
            .await?;
        self.bolt
            .run(MemgraphStatement::ClearScopeNodes.text(), self.scope_param()?)
            .await?;
        for group in &cut.nodes {
            let slots = [(Slot::Label, &group.label)];
            self.bolt
                .batches_with(
                    &MemgraphStatement::LoadNodesTyped.bound(&slots),
                    bolt::node_params(group.nodes(graph)),
                    BATCH,
                    self.scope_param()?,
                )
                .await?;
        }
        for group in &cut.edges {
            let slots = [
                (Slot::From, &group.from),
                (Slot::To, &group.to),
                (Slot::Type, &group.kind),
            ];
            self.bolt
                .batches_with(
                    &MemgraphStatement::LoadEdgesTyped.bound(&slots),
                    bolt::edge_params(group.edges(graph)),
                    BATCH,
                    self.scope_param()?,
                )
                .await?;
        }
        Ok(())
    }

    async fn load_flat(&self, graph: &Graph) -> Result<()> {
        self.bolt.run(MemgraphStatement::Clear.text(), Vec::new()).await?;
        // ### An index that does not exist yet is not an error.
        self.bolt
            .run(MemgraphStatement::DropIndex.text(), Vec::new())
            .await
            .ok();
        self.bolt.run(MemgraphStatement::CreateIndex.text(), Vec::new()).await?;
        self.bolt
            .batches(
                MemgraphStatement::LoadNodes.text(),
                bolt::node_params(graph.nodes.iter()),
                BATCH,
            )
            .await?;
        self.bolt
            .batches(
                MemgraphStatement::LoadEdges.text(),
                bolt::edge_params(graph.edges.iter()),
                BATCH,
            )
            .await
    }

    /// The graph the server holds.
    ///
    /// # Errors
    /// The server refuses a statement, or a property is not what the driver wrote.
    pub async fn read(&self) -> Result<Graph> {
        let (nodes, edges) = match self.mapping.mode {
            Mode::Flat => (MemgraphStatement::ReadNodes.text(), MemgraphStatement::ReadEdges.text()),
            Mode::Typed => (TypedStatement::ReadNodes.text(), TypedStatement::ReadEdges.text()),
        };
        let scope = match self.mapping.mode {
            Mode::Flat => Vec::new(),
            Mode::Typed => self.scope_param()?,
        };
        let nodes = self.bolt.rows(nodes, scope.clone()).await?;
        let edges = self.bolt.rows(edges, scope).await?;
        flat::graph(
            nodes.iter().map(bolt::node_row).collect::<Result<_>>()?,
            edges.iter().map(bolt::edge_row).collect::<Result<_>>()?,
        )
    }

    /// The pairs of ids joined by an edge of a type between nodes of two labels, as the document names them.
    ///
    /// # Errors
    /// The mapping is flat, a label has no name, or the server refuses the statement.
    pub async fn linked(&self, from: &str, kind: &str, to: &str) -> Result<BTreeSet<(String, String)>> {
        let text = self.mapping.linked(TypedStatement::Linked.text(), from, kind, to)?;
        bolt::pairs(&self.bolt.rows(&text, self.scope_param()?).await?)
    }
}
