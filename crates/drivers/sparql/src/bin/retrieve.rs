//! `egraph-sparql-retrieve`: a dataset ingested typed and scoped, then seeded retrieval requests of every kind, each
//! answer checked against the graph in process and timed. A smoke of what an ingest wrote, one client, not a benchmark.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Parser;
use egraph_naming::Scope;
use egraph_naming::retrieve::{Reference, Shape};
use egraph_sparql::arm::open;
use egraph_sparql::bank::Engine;
use egraph_sparql::dataset;
use egraph_sparql::error::Result;
use egraph_sparql::mapping::Mapping;
use egraph_sparql::rdf::ingest;
use egraph_sparql::retrieve::retrieve;
use serde::Serialize;

const SCHEMA: &str = "retrieval/1";
const LOADAVG: &str = "/proc/loadavg";
/// The requests of a kind whose answer differed from the oracle's, kept in the result.
const KEPT: usize = 3;

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "egraph-sparql-retrieve",
    version,
    about = "Ingest a dataset typed and scoped, then answer seeded retrieval requests and check them against the graph"
)]
struct Cli {
    #[arg(long, value_enum)]
    engine: Engine,
    /// A Graphalytics directory with `.vlabel` and `.etype` sidecars.
    #[arg(long)]
    dataset: PathBuf,
    #[arg(long, default_value = "retrieval")]
    scope: Scope,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Requests per kind.
    #[arg(long, default_value_t = 100)]
    count: usize,
    /// Where the engine keeps its files and container records.
    #[arg(long)]
    work: PathBuf,
    #[arg(long)]
    out: PathBuf,
}

/// One kind of request, as it went.
#[derive(Debug, Serialize)]
struct Question {
    kind: &'static str,
    requests: usize,
    equal: usize,
    differing: Vec<String>,
    p50_ms: f64,
    p99_ms: f64,
    /// What the answers held on average (ids, pairs, nodes), to read the latency against.
    mean_size: f64,
}

/// The result file.
#[derive(Debug, Serialize)]
struct Outcome {
    schema: &'static str,
    engine: &'static str,
    version: String,
    dataset: String,
    scope: String,
    nodes: usize,
    edges: usize,
    seed: u64,
    load_ms: f64,
    loadavg_before: String,
    loadavg_after: String,
    kinds: Vec<Question>,
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn loadavg() -> String {
    fs::read_to_string(LOADAVG).map_or_else(
        |_| String::new(),
        |text| text.split_whitespace().take(3).collect::<Vec<_>>().join(" "),
    )
}

/// The value below which `share` of the sorted samples fall.
fn percentile(sorted: &[Duration], share: f64) -> Duration {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into a short list"
    )]
    let at = ((sorted.len() as f64 * share).ceil() as usize).saturating_sub(1);
    sorted.get(at).copied().unwrap_or_default()
}

fn run(cli: &Cli) -> Result<usize> {
    let read = dataset::read(&cli.dataset)?;
    let graph = read.graph();
    let mapping = Mapping {
        scope: Some(cli.scope.clone()),
        ..Mapping::default()
    };
    fs::create_dir_all(&cli.work)?;
    let mut store = open(cli.engine, &cli.work)?;
    let before = loadavg();
    let started = Instant::now();
    ingest(store.as_mut(), &graph, &mapping)?;
    let load = started.elapsed();
    let oracle = Reference::of(&graph);
    let mut kinds = Vec::new();
    for shape in Shape::ALL {
        let (mut times, mut equal, mut differing, mut size) = (Vec::new(), 0, Vec::new(), 0);
        let requests = oracle.sample(cli.seed, shape, cli.count);
        for request in &requests {
            let asked = Instant::now();
            let answer = retrieve(store.as_ref(), &mapping, request)?;
            times.push(asked.elapsed());
            size += answer.size();
            match (oracle.agrees(request, &answer), differing.len() < KEPT) {
                (true, _) => equal += 1,
                (false, true) => differing.push(format!("{request:?}")),
                (false, false) => {}
            }
        }
        times.sort();
        writeln!(
            std::io::stderr(),
            "{shape}: {} requests, p50 {:.1} ms, max {:.1} ms",
            requests.len(),
            millis(percentile(&times, 0.5)),
            millis(percentile(&times, 1.0))
        )?;
        #[allow(clippy::cast_precision_loss, reason = "a count of requests")]
        let mean_size = size as f64 / requests.len().max(1) as f64;
        kinds.push(Question {
            kind: shape.name(),
            requests: requests.len(),
            equal,
            differing,
            p50_ms: millis(percentile(&times, 0.5)),
            p99_ms: millis(percentile(&times, 0.99)),
            mean_size,
        });
    }
    let wrong = kinds.iter().map(|kind| kind.requests - kind.equal).sum();
    fs::create_dir_all(&cli.out)?;
    fs::write(
        cli.out.join(format!("{}-{}.json", cli.engine.name(), read.name)),
        serde_json::to_string_pretty(&Outcome {
            schema: SCHEMA,
            engine: cli.engine.name(),
            version: store.version(),
            dataset: read.name.clone(),
            scope: cli.scope.to_string(),
            nodes: graph.nodes.len(),
            edges: graph.edges.len(),
            seed: cli.seed,
            load_ms: millis(load),
            loadavg_before: before,
            loadavg_after: loadavg(),
            kinds,
        })?,
    )?;
    Ok(wrong)
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(wrong) => {
            writeln!(
                std::io::stderr(),
                "egraph-sparql-retrieve: {wrong} answers differ from the oracle"
            )
            .ok();
            ExitCode::FAILURE
        }
        Err(error) => {
            writeln!(std::io::stderr(), "egraph-sparql-retrieve: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
