//! Memgraph with MAGE: Bolt for the data, query modules for the algorithms, run on the store itself.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use egraph_core::model::graph::Graph;
use egraph_core::naming::Mode;
use neo4rs::BoltType;

use crate::bank::memgraph::MemgraphStatement;
use crate::bank::row::param;
use crate::bank::server::{self, BATCH};
use crate::bank::typed::{Slot, TypedStatement};
use crate::bolt::{self, Bolt, Endpoint};
use crate::error::{Error, Result};
use crate::flat;
use crate::mapping::Mapping;
use crate::model::{Algorithm, Engine, Output, Params, Run, Value};

const ENDPOINT: Endpoint = Endpoint {
    uri: server::memgraph::URI,
    user: server::memgraph::USER,
    password: server::memgraph::PASSWORD,
    database: server::memgraph::DATABASE,
};

/// The Memgraph provider.
pub struct MemgraphDriver {
    bolt: Bolt,
    mapping: Mapping,
    version: String,
}

impl MemgraphDriver {
    /// Connects and checks the server is the version the statements were measured against.
    ///
    /// # Errors
    /// The server does not answer, or is another version.
    pub async fn connect(mapping: Mapping) -> Result<Self> {
        let bolt = Bolt::connect(ENDPOINT).await?;
        let version = bolt.version(MemgraphStatement::Version.text()).await?;
        bolt::pinned(Engine::Memgraph, &version, server::memgraph::PINNED)?;
        Ok(Self { bolt, mapping, version })
    }

    /// The server's version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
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

    async fn load_typed(&self, graph: &Graph) -> Result<()> {
        let plan = self.mapping.plan(graph)?;
        self.bolt.run(MemgraphStatement::Clear.text(), Vec::new()).await?;
        for group in &plan.nodes {
            let slots = [(Slot::Label, &group.label)];
            // ### An index that does not exist yet is not an error.
            self.bolt
                .run(&MemgraphStatement::DropIndexTyped.bound(&slots), Vec::new())
                .await
                .ok();
            self.bolt
                .run(&MemgraphStatement::CreateIndexTyped.bound(&slots), Vec::new())
                .await?;
            self.bolt
                .batches(
                    &MemgraphStatement::LoadNodesTyped.bound(&slots),
                    group.rows.iter().map(bolt::node_param).collect(),
                    BATCH,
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
                .batches(
                    &MemgraphStatement::LoadEdgesTyped.bound(&slots),
                    group.rows.iter().map(bolt::edge_param).collect(),
                    BATCH,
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
        let nodes = self.bolt.rows(nodes, Vec::new()).await?;
        let edges = self.bolt.rows(edges, Vec::new()).await?;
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
        let text = self.mapping.linked(from, kind, to)?;
        bolt::pairs(&self.bolt.rows(&text, Vec::new()).await?)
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
        let arguments = [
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
