//! Neo4j Community with GDS Community: Bolt for the data, `gds.*` for the algorithms.

use std::time::Instant;

use std::collections::BTreeSet;

use egraph_core::model::graph::Graph;
use egraph_naming::Mode;
use neo4rs::BoltType;

use crate::bank::neo4j::{NATURAL, Neo4jStatement, UNDIRECTED};
use crate::bank::row::param;
use crate::bank::server::{self, BATCH, PROJECTION};
use crate::bank::typed::{Slot, TypedStatement};
use crate::bolt::{self, Bolt, Endpoint};
use crate::error::{Error, Result};
use crate::flat;
use crate::mapping::Mapping;
use crate::model::{Algorithm, Dialect, Engine, Params, Run};
use egraph_naming::Scope;

use crate::counts::Counts;

const fn endpoint(uri: &str) -> Endpoint<'_> {
    Endpoint {
        uri,
        user: server::neo4j::USER,
        password: server::neo4j::PASSWORD,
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
        Self::connect_at(server::neo4j::URI, dialect, mapping).await
    }

    /// Connects like `connect` to a server of the pinned image answering elsewhere: a throwaway one on another port.
    ///
    /// # Errors
    /// The server does not answer, or is another version.
    pub async fn connect_at(uri: &str, dialect: Dialect, mapping: Mapping) -> Result<Self> {
        let bolt = Bolt::connect(endpoint(uri)).await?;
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

    fn scope_param(&self) -> Result<Vec<(&'static str, BoltType)>> {
        Ok(vec![(param::SCOPE, BoltType::from(self.mapping.scope()?.as_str()))])
    }

    async fn load_run(&self, statement: Neo4jStatement, params: Vec<(&str, BoltType)>) -> Result<()> {
        self.bolt.run(&statement.text(self.dialect), params).await
    }

    /// Procedures stream lazily: the rows are pulled, or a discarded call never runs.
    async fn drop_projection(&self) -> Result<()> {
        let text = Neo4jStatement::Drop.text(self.dialect);
        self.bolt
            .rows(&text, vec![(param::GRAPH, BoltType::from(PROJECTION))])
            .await
            .map(drop)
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
        let plan = self.mapping.plan(graph)?;
        self.load_run(Neo4jStatement::ConstraintScope, Vec::new()).await?;
        self.load_run(Neo4jStatement::ClearScopeEdges, self.scope_param()?)
            .await?;
        self.load_run(Neo4jStatement::ClearScopeNodes, self.scope_param()?)
            .await?;
        for group in &plan.nodes {
            let slots = [(Slot::Label, &group.label)];
            self.bolt
                .batches_with(
                    &Neo4jStatement::LoadNodesTyped.bound(self.dialect, &slots),
                    group.rows.iter().map(bolt::node_param).collect(),
                    BATCH,
                    self.scope_param()?,
                )
                .await?;
        }
        for group in &plan.edges {
            let slots = [
                (Slot::From, &group.from),
                (Slot::To, &group.to),
                (Slot::Type, &group.kind),
            ];
            self.bolt
                .batches_with(
                    &Neo4jStatement::LoadEdgesTyped.bound(self.dialect, &slots),
                    group.rows.iter().map(bolt::edge_param).collect(),
                    BATCH,
                    self.scope_param()?,
                )
                .await?;
        }
        Ok(())
    }

    async fn load_flat(&self, graph: &Graph) -> Result<()> {
        let (nodes, edges) = flat::rows(graph)?;
        self.load_run(Neo4jStatement::ClearEdges, Vec::new()).await?;
        self.load_run(Neo4jStatement::ClearNodes, Vec::new()).await?;
        self.load_run(Neo4jStatement::Constraint, Vec::new()).await?;
        let nodes = nodes.iter().map(bolt::node_param).collect();
        let edges = edges.iter().map(bolt::edge_param).collect();
        self.bolt
            .batches(&Neo4jStatement::LoadNodes.text(self.dialect), nodes, BATCH)
            .await?;
        self.bolt
            .batches(&Neo4jStatement::LoadEdges.text(self.dialect), edges, BATCH)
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

    fn projection(mode: Mode) -> Neo4jStatement {
        match mode {
            Mode::Flat => Neo4jStatement::Project,
            Mode::Typed => Neo4jStatement::ProjectAll,
        }
    }

    fn statement(algorithm: Algorithm, mode: Mode) -> Neo4jStatement {
        match (algorithm, mode) {
            (Algorithm::Bfs, Mode::Typed) => Neo4jStatement::BfsTyped,
            (Algorithm::Sssp, Mode::Typed) => Neo4jStatement::SsspTyped,
            _ => Self::flat_statement(algorithm),
        }
    }

    fn flat_statement(algorithm: Algorithm) -> Neo4jStatement {
        match algorithm {
            Algorithm::Bfs => Neo4jStatement::Bfs,
            Algorithm::Scc => Neo4jStatement::Scc,
            Algorithm::Wcc => Neo4jStatement::Wcc,
            Algorithm::Pagerank => Neo4jStatement::Pagerank,
            Algorithm::Cdlp => Neo4jStatement::Cdlp,
            Algorithm::Louvain => Neo4jStatement::Louvain,
            Algorithm::Layers => Neo4jStatement::Layers,
            Algorithm::Sssp => Neo4jStatement::Sssp,
            Algorithm::Lcc => Neo4jStatement::Lcc,
        }
    }

    fn arguments(algorithm: Algorithm, params: &Params) -> Result<Vec<(&'static str, BoltType)>> {
        let source = match (&params.source, algorithm.rooted()) {
            (Some(id), true) => vec![(param::SOURCE, BoltType::from(id.as_str()))],
            (None, true) => return Err(Error::Source { algorithm }),
            (_, false) => Vec::new(),
        };
        let threads = i64::try_from(params.threads.clamp(1, server::neo4j::MAX_THREADS)).unwrap_or(1);
        Ok([
            vec![
                (param::GRAPH, BoltType::from(PROJECTION)),
                (param::DAMPING, BoltType::from(params.damping)),
                (param::ITERATIONS, BoltType::from(i64::from(params.iterations))),
                (param::THREADS, BoltType::from(threads)),
            ],
            source,
        ]
        .concat())
    }

    /// Projects the graph into GDS, streams the algorithm and drops the projection.
    ///
    /// # Errors
    /// The server refuses a statement, or the algorithm needs a source it was not given.
    pub async fn run(&self, algorithm: Algorithm, params: &Params) -> Result<Run> {
        let scope = match self.mapping.mode {
            Mode::Flat => Vec::new(),
            Mode::Typed => self.scope_param()?,
        };
        let arguments = [Self::arguments(algorithm, params)?, scope].concat();
        let orientation = if params.undirected || algorithm.undirected() {
            UNDIRECTED
        } else {
            NATURAL
        };
        self.drop_projection().await?;
        let started = Instant::now();
        self.bolt
            .rows(
                &Self::projection(self.mapping.mode).text(self.dialect),
                vec![
                    (param::GRAPH, BoltType::from(PROJECTION)),
                    (param::ORIENTATION, BoltType::from(orientation)),
                ],
            )
            .await?;
        let project = started.elapsed();
        let started = Instant::now();
        let rows = self
            .bolt
            .rows(
                &Self::statement(algorithm, self.mapping.mode).text(self.dialect),
                arguments,
            )
            .await;
        let elapsed = started.elapsed();
        self.drop_projection().await?;
        Ok(Run {
            output: bolt::output(&rows?, algorithm.real())?,
            project,
            algorithm: elapsed,
        })
    }
}
