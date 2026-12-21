//! The Cypher family as bench arms: the drivers load the dataset, each engine's own statements (the banks of
//! [`crate::algo`]) run its native algorithm through the drivers' raw door.

pub mod ladybug;
pub mod memgraph;
pub mod neo4j;

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use clap::Parser;
use cypher::bank::row::param::SCOPE;
use cypher::bank::server;
use cypher::mapping::Mapping;
use cypher::memory;
use cypher::model::{Dialect, Engine};
use cypher::provider::Provider;
use cypher::raw::{Cell, Row};
use port::mode::Mode;
use port::scope::Scope;

use crate::arm::{self, OUTPUT, Report, SCHEMA};
use crate::error::{Error, Result};
use crate::graphalytics::Dataset;
use crate::model::{Algorithm, ID, Output, Params, Run, VALUE, Value};

/// Statement parameter names, as the banks spell them.
pub mod param {
    pub const GRAPH: &str = "graph";
    pub const ORIENTATION: &str = "orientation";
    pub const SOURCE: &str = "source";
    pub const DAMPING: &str = "damping";
    pub const ITERATIONS: &str = "iterations";
    pub const THREADS: &str = "threads";
}

/// The arm's command line.
#[derive(Debug, Parser)]
#[command(
    name = "cypher-arm",
    about = "Run one algorithm of the bench contract on one engine of the Cypher family"
)]
pub struct Args {
    #[arg(long, value_enum)]
    pub engine: Engine,
    /// The directory of a Graphalytics dataset: `<name>.v`, `<name>.e`, `<name>.properties`.
    #[arg(long)]
    pub dataset: PathBuf,
    #[arg(long, value_enum)]
    pub algorithm: Algorithm,
    #[arg(long)]
    pub out: PathBuf,
    #[arg(long, default_value_t = 1)]
    pub threads: usize,
    #[arg(long, value_enum, default_value_t = Dialect::Cypher)]
    pub dialect: Dialect,
    /// How the graph is written: `flat` is what the bench measures, `typed` gives the store real labels and types.
    #[arg(long, default_value_t = Mode::Flat)]
    pub mode: Mode,
    /// What a typed ingest owns in the store; typed needs it, flat ignores it.
    #[arg(long)]
    pub scope: Option<Scope>,
}

/// An open engine, how its graph is written and the dialect its statements speak.
pub struct Target<'a> {
    pub provider: &'a Provider,
    pub mapping: &'a Mapping,
    pub dialect: Dialect,
}

impl Target<'_> {
    /// The scope as a statement parameter when the graph is typed; flat statements take none.
    fn scope(&self) -> Result<Vec<(&'static str, Cell)>> {
        match self.mapping.mode {
            Mode::Flat => Ok(Vec::new()),
            Mode::Typed => Ok(vec![(SCOPE, Cell::Text(self.mapping.scope()?.to_string()))]),
        }
    }

    /// The source vertex as a statement parameter when the algorithm starts from one.
    fn source(algorithm: Algorithm, params: &Params) -> Result<Vec<(&'static str, Cell)>> {
        match (&params.source, algorithm.rooted()) {
            (Some(id), true) => Ok(vec![(param::SOURCE, Cell::Text(id.clone()))]),
            (None, true) => Err(Error::Source { algorithm }),
            (_, false) => Ok(Vec::new()),
        }
    }
}

/// Whether the engine runs the algorithm natively.
#[must_use]
pub const fn supports(engine: Engine, algorithm: Algorithm) -> bool {
    match engine {
        Engine::Neo4j => true,
        Engine::Memgraph => memgraph::supports(algorithm),
        Engine::Ladybug => ladybug::supports(algorithm),
    }
}

/// Runs the algorithm on the engine, returning vertex to value.
///
/// # Errors
/// The engine has no such algorithm, refuses a statement, or the algorithm needs a source it was not given.
pub async fn run(target: &Target<'_>, algorithm: Algorithm, params: &Params) -> Result<Run> {
    match target.provider.engine() {
        Engine::Neo4j => neo4j::run(target, algorithm, params).await,
        Engine::Memgraph => memgraph::run(target, algorithm, params).await,
        Engine::Ladybug => ladybug::run(target, algorithm, params).await,
    }
}

/// A row of an algorithm's output: the `id` and the `value`, the value a real number when the algorithm's is.
fn entry(row: &Row, real: bool) -> Result<(String, Value)> {
    let id = match row.get(ID) {
        Some(Cell::Text(id)) => Ok(id.clone()),
        other => Err(Error::Shape(format!("a vertex id as text, got {other:?}"))),
    }?;
    #[allow(clippy::cast_precision_loss, reason = "a distance or a score is far under 2^53")]
    let value = match (row.get(VALUE), real) {
        (Some(Cell::Int(int)), false) => Ok(Value::Int(*int)),
        (Some(Cell::Int(int)), true) => Ok(Value::Real(*int as f64)),
        (Some(Cell::Real(real)), _) => Ok(Value::Real(*real)),
        (other, _) => Err(Error::Shape(format!("a number as the value, got {other:?}"))),
    }?;
    Ok((id, value))
}

/// The sorted output of algorithm rows.
fn output(rows: &[Row], real: bool) -> Result<Output> {
    rows.iter().map(|row| entry(row, real)).collect()
}

/// The traversals leave their source out; it is at distance zero.
fn with_source(mut output: Output, algorithm: Algorithm, source: &str) -> Output {
    output.insert(
        source.to_owned(),
        if algorithm.real() {
            Value::Real(0.0)
        } else {
            Value::Int(0)
        },
    );
    output
}

/// The peak memory of a container since it started, in kB, from its cgroup.
fn container(name: &str) -> Option<u64> {
    let inspected = Command::new("docker")
        .args(["inspect", "--format", "{{.Id}}", name])
        .output()
        .ok()?;
    memory::cgroup_peak(String::from_utf8(inspected.stdout).ok()?.trim())
}

/// Peak memory of an engine in kB, and a note when it is not the engine's alone.
#[must_use]
pub fn peak(engine: Engine) -> (Option<u64>, Option<&'static str>) {
    match engine {
        Engine::Ladybug => (memory::high_water(), Some("embedded: the arm process's own VmHWM")),
        Engine::Neo4j => (
            container(server::neo4j::CONTAINER),
            Some("container peak since it started, JVM heap included"),
        ),
        Engine::Memgraph => (
            container(server::memgraph::CONTAINER),
            Some("container peak since it started"),
        ),
    }
}

/// Runs the arm and writes `result.json` (and `output.tsv` unless the engine lacks the algorithm).
///
/// # Errors
/// The dataset is unreadable, the engine fails, or the output cannot be written.
pub async fn arm(args: &Args) -> Result<Report> {
    let dataset = Dataset::read(&args.dataset)?;
    let mapping = Mapping {
        scope: args.scope.clone(),
        ..Mapping::new(args.mode)
    };
    let provider = Provider::open(args.engine, args.dialect, args.threads, mapping.clone()).await?;
    let mut report = Report {
        schema: SCHEMA,
        arm: format!("cypher-{}", args.engine),
        engine: args.engine.name(),
        version: provider.version().to_owned(),
        algorithm: args.algorithm.name(),
        dataset: dataset.name.clone(),
        threads: args.threads,
        load_ms: 0.0,
        project_ms: 0.0,
        algorithm_ms: 0.0,
        rss_kb: None,
        output: None,
        unsupported: None,
        notes: None,
    };
    fs::create_dir_all(&args.out)?;
    if !supports(args.engine, args.algorithm) {
        report.unsupported = Some(true);
        report.notes = Some(format!("{} has no native {}", args.engine, args.algorithm));
        return arm::write(&args.out, report, None);
    }
    // ### Engines without an undirected mode read an undirected dataset as edges both ways.
    let graph = match (args.engine, dataset.directed) {
        (Engine::Neo4j, _) | (_, true) => dataset.graph.clone(),
        _ => dataset.mirrored(),
    };
    let started = Instant::now();
    provider.load(&graph).await?;
    report.load_ms = arm::millis(started.elapsed());
    let target = Target {
        provider: &provider,
        mapping: &mapping,
        dialect: args.dialect,
    };
    let run = run(&target, args.algorithm, &dataset.params(args.algorithm, args.threads)).await?;
    report.project_ms = arm::millis(run.project);
    report.algorithm_ms = arm::millis(run.algorithm);
    let (peak, note) = peak(args.engine);
    report.rss_kb = peak;
    report.notes = note.map(str::to_owned);
    report.output = Some(OUTPUT);
    arm::write(
        &args.out,
        report,
        Some(&arm::complete(args.algorithm, &dataset, run.output)),
    )
}
