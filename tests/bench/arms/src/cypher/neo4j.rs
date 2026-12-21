//! Neo4j with GDS Community: the graph is projected into GDS's memory, the algorithm streams from the projection and
//! the projection is dropped. The projection is timed apart (`project`).

use std::time::Instant;

use cypher::raw::Cell;
use port::mode::Mode;

use crate::algo::centrality::neo4j::Neo4jCentralityStatement;
use crate::algo::clustering::neo4j::Neo4jClusteringStatement;
use crate::algo::community::neo4j::Neo4jCommunityStatement;
use crate::algo::components::neo4j::Neo4jComponentsStatement;
use crate::algo::layers::neo4j::Neo4jLayersStatement;
use crate::algo::paths::neo4j::Neo4jPathsStatement;
use crate::algo::traversal::neo4j::Neo4jTraversalStatement;
use crate::cypher::{Target, output, param};
use crate::error::Result;
use crate::model::{Algorithm, Params, Run};

/// GDS Community caps every algorithm at four cores.
const MAX_THREADS: usize = 4;

/// The name of the in-memory projection GDS builds for a run.
const PROJECTION: &str = "egraph";

/// Relationship orientations of a GDS projection.
const NATURAL: &str = "NATURAL";
const UNDIRECTED: &str = "UNDIRECTED";

/// The statements that put the graph into GDS's memory and take it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Neo4jProjectionStatement {
    /// The flat store: `Node` vertices and `EDGE` relationships, weights kept.
    Project,
    /// The typed store: every label and every type, weights kept; the engine's own `'*'` projection.
    ProjectAll,
    Drop,
}

impl Neo4jProjectionStatement {
    const fn text(self) -> &'static str {
        match self {
            Self::Project => {
                "CALL gds.graph.project($graph, 'Node', {EDGE: {orientation: $orientation, properties: ['weight']}}) \
                 YIELD nodeCount RETURN nodeCount"
            }
            Self::ProjectAll => {
                "CALL gds.graph.project($graph, 'EGraph', {ALL: {type: '*', orientation: $orientation, \
                 properties: ['weight']}}) YIELD nodeCount RETURN nodeCount"
            }
            Self::Drop => "CALL gds.graph.drop($graph, false) YIELD graphName RETURN graphName",
        }
    }
}

/// The statement an algorithm runs on this engine, by the way the graph is written.
fn statement(algorithm: Algorithm, mode: Mode) -> &'static str {
    match (algorithm, mode) {
        (Algorithm::Bfs, Mode::Flat) => Neo4jTraversalStatement::Bfs.text(),
        (Algorithm::Bfs, Mode::Typed) => Neo4jTraversalStatement::BfsTyped.text(),
        (Algorithm::Sssp, Mode::Flat) => Neo4jPathsStatement::Sssp.text(),
        (Algorithm::Sssp, Mode::Typed) => Neo4jPathsStatement::SsspTyped.text(),
        (Algorithm::Wcc, _) => Neo4jComponentsStatement::Wcc.text(),
        (Algorithm::Scc, _) => Neo4jComponentsStatement::Scc.text(),
        (Algorithm::Pagerank, _) => Neo4jCentralityStatement::Pagerank.text(),
        (Algorithm::Cdlp, _) => Neo4jCommunityStatement::Cdlp.text(),
        (Algorithm::Louvain, _) => Neo4jCommunityStatement::Louvain.text(),
        (Algorithm::Layers, _) => Neo4jLayersStatement::Layers.text(),
        (Algorithm::Lcc, _) => Neo4jClusteringStatement::Lcc.text(),
    }
}

/// The statement as the dialect writes it.
fn dialect(target: &Target<'_>, text: &str) -> String {
    format!("{}{text}", target.dialect.prefix())
}

/// Projects the graph into GDS, streams the algorithm and drops the projection.
///
/// # Errors
/// The server refuses a statement, or the algorithm needs a source it was not given.
pub async fn run(target: &Target<'_>, algorithm: Algorithm, params: &Params) -> Result<Run> {
    let threads = i64::try_from(params.threads.clamp(1, MAX_THREADS)).unwrap_or(1);
    let arguments: Vec<(&str, Cell)> = [
        vec![
            (param::GRAPH, Cell::Text(PROJECTION.to_owned())),
            (param::DAMPING, Cell::Real(params.damping)),
            (param::ITERATIONS, Cell::Int(i64::from(params.iterations))),
            (param::THREADS, Cell::Int(threads)),
        ],
        Target::source(algorithm, params)?,
        target.scope()?,
    ]
    .concat();
    let orientation = if params.undirected || algorithm.undirected() {
        UNDIRECTED
    } else {
        NATURAL
    };
    let projection = match target.mapping.mode {
        Mode::Flat => Neo4jProjectionStatement::Project,
        Mode::Typed => Neo4jProjectionStatement::ProjectAll,
    };
    let graph = [(param::GRAPH, Cell::Text(PROJECTION.to_owned()))];
    // ### Procedures stream lazily: the rows are pulled, or a discarded call never runs.
    target
        .provider
        .rows(&[], &dialect(target, Neo4jProjectionStatement::Drop.text()), &graph)
        .await?;
    let started = Instant::now();
    target
        .provider
        .rows(
            &[],
            &dialect(target, projection.text()),
            &[
                (param::GRAPH, Cell::Text(PROJECTION.to_owned())),
                (param::ORIENTATION, Cell::Text(orientation.to_owned())),
            ],
        )
        .await?;
    let project = started.elapsed();
    let started = Instant::now();
    let rows = target
        .provider
        .rows(
            &[],
            &dialect(target, statement(algorithm, target.mapping.mode)),
            &arguments,
        )
        .await;
    let elapsed = started.elapsed();
    target
        .provider
        .rows(&[], &dialect(target, Neo4jProjectionStatement::Drop.text()), &graph)
        .await?;
    Ok(Run {
        output: output(&rows?, algorithm.real())?,
        project,
        algorithm: elapsed,
    })
}
