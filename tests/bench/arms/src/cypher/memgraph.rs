//! Memgraph with MAGE: the algorithms are query modules run on the store itself, no projection.

use std::time::Instant;

use cypher::raw::Cell;
use port::mode::Mode;

use crate::algo::centrality::memgraph::MemgraphCentralityStatement;
use crate::algo::clustering::memgraph::MemgraphClusteringStatement;
use crate::algo::community::memgraph::MemgraphCommunityStatement;
use crate::algo::components::memgraph::MemgraphComponentsStatement;
use crate::algo::paths::memgraph::MemgraphPathsStatement;
use crate::algo::traversal::memgraph::MemgraphTraversalStatement;
use crate::cypher::{Target, output, param, with_source};
use crate::error::{Error, Result};
use crate::model::{Algorithm, Params, Run};
use cypher::model::Engine;
use std::time::Duration;

/// Whether MAGE has the algorithm.
#[must_use]
pub const fn supports(algorithm: Algorithm) -> bool {
    !matches!(algorithm, Algorithm::Cdlp | Algorithm::Layers)
}

/// The statement an algorithm runs on this engine, by the way the graph is written; none where MAGE ships no module.
fn statement(algorithm: Algorithm, mode: Mode) -> Option<&'static str> {
    match (algorithm, mode) {
        (Algorithm::Bfs, Mode::Flat) => Some(MemgraphTraversalStatement::Bfs.text()),
        (Algorithm::Bfs, Mode::Typed) => Some(MemgraphTraversalStatement::BfsTyped.text()),
        (Algorithm::Sssp, Mode::Flat) => Some(MemgraphPathsStatement::Sssp.text()),
        (Algorithm::Sssp, Mode::Typed) => Some(MemgraphPathsStatement::SsspTyped.text()),
        (Algorithm::Wcc, _) => Some(MemgraphComponentsStatement::Wcc.text()),
        (Algorithm::Scc, _) => Some(MemgraphComponentsStatement::Scc.text()),
        (Algorithm::Pagerank, _) => Some(MemgraphCentralityStatement::Pagerank.text()),
        (Algorithm::Louvain, _) => Some(MemgraphCommunityStatement::Louvain.text()),
        (Algorithm::Lcc, _) => Some(MemgraphClusteringStatement::Lcc.text()),
        (Algorithm::Cdlp | Algorithm::Layers, _) => None,
    }
}

/// Runs the algorithm on the store.
///
/// # Errors
/// The engine has no such algorithm, the server refuses the statement, or a source is missing.
pub async fn run(target: &Target<'_>, algorithm: Algorithm, params: &Params) -> Result<Run> {
    let statement = statement(algorithm, target.mapping.mode).ok_or(Error::Unsupported {
        engine: Engine::Memgraph,
        algorithm,
        reason: "MAGE ships no such module",
    })?;
    let threads = i64::try_from(params.threads.max(1)).unwrap_or(1);
    let arguments: Vec<(&str, Cell)> = [
        target.scope()?,
        vec![
            (param::DAMPING, Cell::Real(params.damping)),
            (param::ITERATIONS, Cell::Int(i64::from(params.iterations))),
            (param::THREADS, Cell::Int(threads)),
        ],
        Target::source(algorithm, params)?,
    ]
    .concat();
    let started = Instant::now();
    let rows = target.provider.rows(&[], statement, &arguments).await?;
    let elapsed = started.elapsed();
    let output = output(&rows, algorithm.real())?;
    Ok(Run {
        output: match (algorithm.rooted(), &params.source) {
            (true, Some(id)) => with_source(output, algorithm, id),
            _ => output,
        },
        project: Duration::ZERO,
        algorithm: elapsed,
    })
}
