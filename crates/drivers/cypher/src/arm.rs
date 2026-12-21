//! The bench arm: one engine, one dataset, one algorithm, a `bench/1` result.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::Parser;
use egraph_naming::{Mode, Scope};
use serde::Serialize;

use crate::error::Result;
use crate::graphalytics::Dataset;
use crate::mapping::Mapping;
use crate::memory;
use crate::model::{Algorithm, Dialect, Engine, Output, Value};
use crate::provider::Provider;

const SCHEMA: &str = "bench/1";
const RESULT: &str = "result.json";
const OUTPUT: &str = "output.tsv";

/// The arm's command line.
#[derive(Debug, Parser)]
#[command(
    name = "egraph-cypher-arm",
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

/// `result.json` of `bench/1`.
#[derive(Debug, Serialize, PartialEq)]
pub struct Report {
    pub schema: &'static str,
    pub arm: String,
    pub engine: &'static str,
    pub version: String,
    pub algorithm: &'static str,
    pub dataset: String,
    pub threads: usize,
    pub load_ms: f64,
    pub project_ms: f64,
    pub algorithm_ms: f64,
    pub rss_kb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsupported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Every vertex of the dataset in the output: the engines return only what a search reached, Graphalytics lists
/// the rest as unreached (`i64::MAX` hops, an infinite distance).
fn complete(algorithm: Algorithm, dataset: &Dataset, mut output: Output) -> Output {
    let unreached = match algorithm {
        Algorithm::Bfs => Some(Value::Int(i64::MAX)),
        Algorithm::Sssp => Some(Value::Real(f64::INFINITY)),
        _ => None,
    };
    if let Some(value) = unreached {
        dataset.graph.nodes.iter().for_each(|node| {
            output.entry(node.id.clone()).or_insert(value);
        });
    }
    output
}

/// Vertex order of the output: numeric when every id is, else by text.
fn tsv(output: &Output) -> String {
    let mut entries: Vec<_> = output.iter().collect();
    let numeric = entries.iter().all(|(id, _)| id.parse::<u64>().is_ok());
    entries.sort_by_cached_key(|(id, _)| (numeric.then(|| id.parse::<u64>().ok()).flatten(), (*id).clone()));
    entries.iter().fold(String::new(), |mut text, (id, value)| {
        writeln!(text, "{id}\t{value}").ok();
        text
    })
}

/// Runs the arm and writes `result.json` (and `output.tsv` unless the engine lacks the algorithm).
///
/// # Errors
/// The dataset is unreadable, the engine fails, or the output cannot be written.
pub async fn run(args: &Args) -> Result<Report> {
    let dataset = Dataset::read(&args.dataset)?;
    let provider = Provider::open(
        args.engine,
        args.dialect,
        args.threads,
        Mapping {
            scope: args.scope.clone(),
            ..Mapping::new(args.mode)
        },
    )
    .await?;
    let mut report = Report {
        schema: SCHEMA,
        arm: format!("egraph-cypher-{}", args.engine),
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
    if !Provider::supports(args.engine, args.algorithm) {
        report.unsupported = Some(true);
        report.notes = Some(format!("{} has no native {}", args.engine, args.algorithm));
        return write(&args.out, report, None);
    }
    // ### Engines without an undirected mode read an undirected dataset as edges both ways.
    let graph = match (args.engine, dataset.directed) {
        (Engine::Neo4j, _) | (_, true) => dataset.graph.clone(),
        _ => dataset.mirrored(),
    };
    let started = Instant::now();
    provider.load(&graph).await?;
    report.load_ms = millis(started.elapsed());
    let run = provider
        .run(args.algorithm, &dataset.params(args.algorithm, args.threads))
        .await?;
    report.project_ms = millis(run.project);
    report.algorithm_ms = millis(run.algorithm);
    let (peak, note) = memory::peak(args.engine);
    report.rss_kb = peak;
    report.notes = note.map(str::to_owned);
    report.output = Some(OUTPUT);
    write(&args.out, report, Some(&complete(args.algorithm, &dataset, run.output)))
}

fn write(out: &Path, report: Report, output: Option<&Output>) -> Result<Report> {
    output
        .map(|output| fs::write(out.join(OUTPUT), tsv(output)))
        .transpose()?;
    fs::write(out.join(RESULT), serde_json::to_string_pretty(&report)?)?;
    Ok(report)
}

impl Report {
    /// Whether the report says the engine could not run the algorithm.
    #[must_use]
    pub fn skipped(&self) -> bool {
        self.unsupported == Some(true)
    }
}
