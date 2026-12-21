//! Neo4j Community: Bolt for the data.

use std::collections::BTreeSet;

use kernel::model::graph::Graph;
use neo4rs::BoltType;
use port::mode::Mode;

use crate::bank::neo4j::Neo4jStatement;
use crate::bank::row::param;
use crate::bank::server::{self, BATCH};
use crate::bank::typed::{Slot, TypedStatement};
use crate::engine::bolt::{self, Bolt, Endpoint};
use crate::error::Result;
use crate::ingest::flat;
use crate::mapping::Mapping;
use crate::model::{Dialect, Engine, Login};
#[cfg(feature = "raw")]
use crate::raw::{Cell, Row};
use port::scope::Scope;

use crate::ingest::counts::Counts;

fn endpoint<'a>(uri: &'a str, login: Option<Login<'a>>) -> Endpoint<'a> {
    let login = login.unwrap_or(Login {
        user: server::neo4j::USER,
        password: server::neo4j::PASSWORD,
    });
    Endpoint {
        uri,
        user: login.user,
        password: login.password,
        database: server::neo4j::DATABASE,
    }
}

/// The Neo4j provider.
#[derive(Clone)]
pub struct Neo4jDriver {
    pub(crate) bolt: Bolt,
    pub(crate) dialect: Dialect,
    pub(crate) mapping: Mapping,
    version: String,
}

impl Neo4jDriver {
    /// Connects and checks the server is the version the statements were measured against.
    ///
    /// # Errors
    /// The server does not answer, or is another version.
    pub async fn connect(dialect: Dialect, mapping: Mapping) -> Result<Self> {
        Self::connect_at(server::neo4j::URI, None, dialect, mapping).await
    }

    /// Connects like `connect` to a server of the pinned version answering at `uri`, as `login` or the test login.
    ///
    /// # Errors
    /// The server does not answer, refuses the login, or is another version.
    pub async fn connect_at(uri: &str, login: Option<Login<'_>>, dialect: Dialect, mapping: Mapping) -> Result<Self> {
        let bolt = Bolt::connect(endpoint(uri, login)).await?;
        let version = bolt.version(&Neo4jStatement::Version.text(dialect)).await?;
        bolt::pinned(Engine::Neo4j, &version, server::neo4j::PINNED)?;
        Ok(Self {
            bolt,
            dialect,
            mapping,
            version,
        })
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

    async fn load_run(&self, statement: Neo4jStatement, params: Vec<(&str, BoltType)>) -> Result<()> {
        self.bolt.run(&statement.text(self.dialect), params).await
    }

    /// Replaces what the server holds with the graph: constraint first, then nodes, then edges, in batches.
    /// Typed, one batched statement per label and per type with its end labels, each constrained on `id`.
    ///
    /// # Errors
    /// The server refuses a statement, or the mapping cannot name the graph's labels.
    pub async fn load(&self, graph: &Graph) -> Result<()> {
        match self.mapping.mode {
            Mode::Flat => self.load_flat(graph).await,
            Mode::Typed => self.load_typed(graph).await,
        }
    }

    /// Puts the scope's uniqueness constraint on a database `neo4j-admin database import full` built: the importer
    /// writes the nodes and edges, not the schema, and a Bolt load leaves the constraint behind it.
    ///
    /// # Errors
    /// The server refuses the statement (an id repeats inside the scope).
    pub async fn index(&self) -> Result<()> {
        self.load_run(Neo4jStatement::ConstraintScope, Vec::new()).await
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
        self.load_run(Neo4jStatement::ConstraintScope, Vec::new()).await?;
        self.load_run(Neo4jStatement::ClearScopeEdges, self.scope_param()?)
            .await?;
        self.load_run(Neo4jStatement::ClearScopeNodes, self.scope_param()?)
            .await?;
        for group in &cut.nodes {
            let slots = [(Slot::Label, &group.label)];
            self.bolt
                .batches_with(
                    &Neo4jStatement::LoadNodesTyped.bound(self.dialect, &slots),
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
                    &Neo4jStatement::LoadEdgesTyped.bound(self.dialect, &slots),
                    bolt::edge_params(group.edges(graph)),
                    BATCH,
                    self.scope_param()?,
                )
                .await?;
        }
        Ok(())
    }

    async fn load_flat(&self, graph: &Graph) -> Result<()> {
        self.load_run(Neo4jStatement::ClearEdges, Vec::new()).await?;
        self.load_run(Neo4jStatement::ClearNodes, Vec::new()).await?;
        self.load_run(Neo4jStatement::Constraint, Vec::new()).await?;
        self.bolt
            .batches(
                &Neo4jStatement::LoadNodes.text(self.dialect),
                bolt::node_params(graph.nodes.iter()),
                BATCH,
            )
            .await?;
        self.bolt
            .batches(
                &Neo4jStatement::LoadEdges.text(self.dialect),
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
            Mode::Flat => (
                Neo4jStatement::ReadNodes.text(self.dialect),
                Neo4jStatement::ReadEdges.text(self.dialect),
            ),
            Mode::Typed => (
                TypedStatement::ReadNodes.text().to_owned(),
                TypedStatement::ReadEdges.text().to_owned(),
            ),
        };
        let scope = match self.mapping.mode {
            Mode::Flat => Vec::new(),
            Mode::Typed => self.scope_param()?,
        };
        let nodes = self.bolt.rows(&nodes, scope.clone()).await?;
        let edges = self.bolt.rows(&edges, scope).await?;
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
