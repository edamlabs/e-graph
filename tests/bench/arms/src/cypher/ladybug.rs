//! Ladybug, embedded: the recursive-relationship traversals, run on the store itself. Its `algo` extension needs
//! `libnetworkit` and `libarrow` beside it and does not load into the statically linked crate, so every other algorithm
//! is unsupported.

use std::time::{Duration, Instant};

use cypher::bank::ladybug::LadybugStatement;
use cypher::model::Engine;
use cypher::raw::Cell;
use port::mode::Mode;

use crate::algo::paths::ladybug::LadybugPathsStatement;
use crate::algo::traversal::ladybug::LadybugTraversalStatement;
use crate::cypher::{Target, output, param, with_source};
use crate::error::{Error, Result};
use crate::model::{Algorithm, Params, Run};

/// What a traversal needs to know before it can set its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LadybugNodesStatement {
    /// How many nodes the flat table holds.
    Count,
}

impl LadybugNodesStatement {
    const fn text(self) -> &'static str {
        match self {
            Self::Count => "MATCH (n:Node) RETURN count(n)",
        }
    }
}

/// Whether the engine runs the algorithm without its `algo` extension, which this build cannot load.
#[must_use]
pub const fn supports(algorithm: Algorithm) -> bool {
    matches!(algorithm, Algorithm::Bfs | Algorithm::Sssp)
}

/// The statement a traversal runs on this engine, its depth bound, by the way the graph is written.
fn statement(algorithm: Algorithm, mode: Mode, depth: usize) -> String {
    match (algorithm, mode) {
        (Algorithm::Sssp, Mode::Flat) => LadybugPathsStatement::Sssp.text(depth),
        (Algorithm::Sssp, Mode::Typed) => LadybugPathsStatement::SsspTyped.text(depth),
        (_, Mode::Flat) => LadybugTraversalStatement::Bfs.text(depth),
        (_, Mode::Typed) => LadybugTraversalStatement::BfsTyped.text(depth),
    }
}

/// How many nodes the graph holds: the most hops a shortest path can take.
async fn nodes(target: &Target<'_>) -> Result<usize> {
    let (text, scope) = match target.mapping.mode {
        Mode::Flat => (LadybugNodesStatement::Count.text().to_owned(), Vec::new()),
        Mode::Typed => (LadybugStatement::CountScoped.text("", 0, false), target.scope()?),
    };
    let rows = target.provider.rows(&[], &text, &scope).await?;
    match rows.first().and_then(|row| row.values().next()) {
        Some(Cell::Int(count)) => Ok(usize::try_from(*count).unwrap_or(1)),
        other => Err(Error::Shape(format!("node count: {other:?}"))),
    }
}

/// Runs a traversal from the source on the store itself.
///
/// # Errors
/// The algorithm is one only the `algo` extension has, the source is missing, or the engine refuses the statement.
pub async fn run(target: &Target<'_>, algorithm: Algorithm, params: &Params) -> Result<Run> {
    if !supports(algorithm) {
        return Err(Error::Unsupported {
            engine: Engine::Ladybug,
            algorithm,
            reason: "its `algo` extension needs libnetworkit and libarrow beside it and does not load into the embedded crate",
        });
    }
    let source = params.source.clone().ok_or(Error::Source { algorithm })?;
    let depth = nodes(target).await?.max(1);
    // ### The depth limit is the connection's setting: it travels with the statement that needs it.
    let arguments: Vec<(&str, Cell)> = [vec![(param::SOURCE, Cell::Text(source.clone()))], target.scope()?].concat();
    let statement = statement(algorithm, target.mapping.mode, depth);
    let started = Instant::now();
    let rows = target
        .provider
        .rows(
            &[&LadybugStatement::MaxDepth.text("", depth, false)],
            &statement,
            &arguments,
        )
        .await?;
    let elapsed = started.elapsed();
    Ok(Run {
        output: with_source(output(&rows, algorithm.real())?, algorithm, &source),
        project: Duration::ZERO,
        algorithm: elapsed,
    })
}
