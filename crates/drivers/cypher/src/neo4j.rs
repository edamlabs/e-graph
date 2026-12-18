//! Neo4j Community with GDS Community: Bolt for the data, `gds.*` for the algorithms.

use std::time::Instant;

use egraph_core::model::graph::Graph;
use neo4rs::BoltType;

use crate::bank::neo4j::{NATURAL, Neo4jStatement, UNDIRECTED};
use crate::bank::row::param;
use crate::bank::server::{self, BATCH, PROJECTION};
use crate::bolt::{self, Bolt, Endpoint};
use crate::error::{Error, Result};
use crate::flat;
use crate::model::{Algorithm, Dialect, Engine, Params, Run};

const ENDPOINT: Endpoint = Endpoint {
    uri: server::neo4j::URI,
    user: server::neo4j::USER,
    password: server::neo4j::PASSWORD,
    database: server::neo4j::DATABASE,
};

/// The Neo4j provider.
pub struct Neo4jDriver {
    bolt: Bolt,
    dialect: Dialect,
    version: String,
}

impl Neo4jDriver {
    /// Connects and checks the server is the version the statements were measured against.
    ///
    /// # Errors
    /// The server does not answer, or is another version.
    pub async fn connect(dialect: Dialect) -> Result<Self> {
        let bolt = Bolt::connect(ENDPOINT).await?;
        let version = bolt.version(&Neo4jStatement::Version.text(dialect)).await?;
        bolt::pinned(Engine::Neo4j, &version, server::neo4j::PINNED)?;
        Ok(Self { bolt, dialect, version })
    }

    /// The server's version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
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
    ///
    /// # Errors
    /// The server refuses a statement.
    pub async fn load(&self, graph: &Graph) -> Result<()> {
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
        let nodes = self
            .bolt
            .rows(&Neo4jStatement::ReadNodes.text(self.dialect), Vec::new())
            .await?;
        let edges = self
            .bolt
            .rows(&Neo4jStatement::ReadEdges.text(self.dialect), Vec::new())
            .await?;
        flat::graph(
            nodes.iter().map(bolt::node_row).collect::<Result<_>>()?,
            edges.iter().map(bolt::edge_row).collect::<Result<_>>()?,
        )
    }

    fn statement(algorithm: Algorithm) -> Neo4jStatement {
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
        let arguments = Self::arguments(algorithm, params)?;
        let orientation = if params.undirected || algorithm.undirected() {
            UNDIRECTED
        } else {
            NATURAL
        };
        self.drop_projection().await?;
        let started = Instant::now();
        self.bolt
            .rows(
                &Neo4jStatement::Project.text(self.dialect),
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
            .rows(&Self::statement(algorithm).text(self.dialect), arguments)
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
