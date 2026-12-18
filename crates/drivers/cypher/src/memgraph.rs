//! Memgraph with MAGE: Bolt for the data, query modules for the algorithms, run on the store itself.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use egraph_core::model::graph::Graph;
use egraph_naming::Mode;
use neo4rs::BoltType;

use crate::bank::memgraph::MemgraphStatement;
use crate::bank::row::param;
use crate::bank::server::{self, BATCH};
use crate::bank::typed::{Slot, TypedStatement};
use crate::bolt::{self, Bolt, Endpoint};
use crate::counts::Counts;
use crate::error::{Error, Result};
use crate::flat;
use crate::mapping::Mapping;
use crate::model::{Algorithm, Engine, Output, Params, Run, Value};
use crate::native;
use egraph_naming::Scope;

const fn endpoint(uri: &str) -> Endpoint<'_> {
    Endpoint {
        uri,
        user: server::memgraph::USER,
        password: server::memgraph::PASSWORD,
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
        Self::connect_at(server::memgraph::URI, mapping).await
    }

    /// Connects like `connect` to a server of the pinned image answering elsewhere: a throwaway one on another port.
    ///
    /// # Errors
    /// The server does not answer, or is another version.
    pub async fn connect_at(uri: &str, mapping: Mapping) -> Result<Self> {
        let bolt = Bolt::connect(endpoint(uri)).await?;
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

    fn scope_param(&self) -> Result<Vec<(&'static str, BoltType)>> {
        Ok(vec![(param::SCOPE, BoltType::from(self.mapping.scope()?.as_str()))])
    }

    /// Whether MAGE has the algorithm.
    #[must_use]
    pub const fn supports(algorithm: Algorithm) -> bool {
        !matches!(algorithm, Algorithm::Cdlp | Algorithm::Layers)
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

    /// [`Self::import`] of files already staged by [`native::memgraph::stage`]: the load alone, so the staging can be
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
        let plan = self.mapping.plan(graph)?;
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
        for group in &plan.nodes {
            let slots = [(Slot::Label, &group.label)];
            self.bolt
                .batches_with(
                    &MemgraphStatement::LoadNodesTyped.bound(&slots),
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
                    &MemgraphStatement::LoadEdgesTyped.bound(&slots),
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
        self.bolt.run(MemgraphStatement::Clear.text(), Vec::new()).await?;
        // ### An index that does not exist yet is not an error.
        self.bolt
            .run(MemgraphStatement::DropIndex.text(), Vec::new())
            .await
            .ok();
        self.bolt.run(MemgraphStatement::CreateIndex.text(), Vec::new()).await?;
        let nodes = nodes.iter().map(bolt::node_param).collect();
        let edges = edges.iter().map(bolt::edge_param).collect();
        self.bolt
            .batches(MemgraphStatement::LoadNodes.text(), nodes, BATCH)
            .await?;
        self.bolt
            .batches(MemgraphStatement::LoadEdges.text(), edges, BATCH)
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

    fn statement(algorithm: Algorithm, mode: Mode) -> Option<MemgraphStatement> {
        match (algorithm, mode) {
            (Algorithm::Bfs, Mode::Typed) => Some(MemgraphStatement::BfsTyped),
            (Algorithm::Sssp, Mode::Typed) => Some(MemgraphStatement::SsspTyped),
            _ => Self::flat_statement(algorithm),
        }
    }

    fn flat_statement(algorithm: Algorithm) -> Option<MemgraphStatement> {
        match algorithm {
            Algorithm::Bfs => Some(MemgraphStatement::Bfs),
            Algorithm::Scc => Some(MemgraphStatement::Scc),
            Algorithm::Wcc => Some(MemgraphStatement::Wcc),
            Algorithm::Pagerank => Some(MemgraphStatement::Pagerank),
            Algorithm::Louvain => Some(MemgraphStatement::Louvain),
            Algorithm::Sssp => Some(MemgraphStatement::Sssp),
            Algorithm::Lcc => Some(MemgraphStatement::Lcc),
            Algorithm::Cdlp | Algorithm::Layers => None,
        }
    }

    /// Runs the algorithm on the store.
    ///
    /// # Errors
    /// The engine has no such algorithm, the server refuses the statement, or a source is missing.
    pub async fn run(&self, algorithm: Algorithm, params: &Params) -> Result<Run> {
        let statement = Self::statement(algorithm, self.mapping.mode).ok_or(Error::Unsupported {
            engine: Engine::Memgraph,
            algorithm,
            reason: "MAGE ships no such module",
        })?;
        let source = match (&params.source, algorithm.rooted()) {
            (Some(id), true) => vec![(param::SOURCE, BoltType::from(id.as_str()))],
            (None, true) => return Err(Error::Source { algorithm }),
            (_, false) => Vec::new(),
        };
        let threads = i64::try_from(params.threads.max(1)).unwrap_or(1);
        let scope = match self.mapping.mode {
            Mode::Flat => Vec::new(),
            Mode::Typed => self.scope_param()?,
        };
        let arguments = [
            scope,
            vec![
                (param::DAMPING, BoltType::from(params.damping)),
                (param::ITERATIONS, BoltType::from(i64::from(params.iterations))),
                (param::THREADS, BoltType::from(threads)),
            ],
            source,
        ]
        .concat();
        let started = Instant::now();
        let rows = self.bolt.rows(statement.text(), arguments).await?;
        let elapsed = started.elapsed();
        let mut output: Output = bolt::output(&rows, algorithm.real())?;
        // ### The traversals leave their source out; it is at distance zero.
        if let (true, Some(id)) = (algorithm.rooted(), &params.source) {
            output.insert(
                id.clone(),
                if algorithm.real() {
                    Value::Real(0.0)
                } else {
                    Value::Int(0)
                },
            );
        }
        Ok(Run {
            output,
            project: Duration::ZERO,
            algorithm: elapsed,
        })
    }
}
