//! `egraph-cypher-retrieve`: a dataset ingested typed and scoped, then seeded retrieval requests of every kind, each
//! answer checked against the graph in process and timed. A smoke of what an ingest wrote, one client, not a benchmark.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Parser;
use egraph_naming::Scope;
use egraph_naming::retrieve::{Reference, Shape};
use serde::Serialize;

use egraph_cypher::error::Result;
use egraph_cypher::graphalytics::Dataset;
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::{Dialect, Engine};
use egraph_cypher::provider::Provider;

const SCHEMA: &str = "retrieval/1";
const LOADAVG: &str = "/proc/loadavg";
/// The requests of a kind whose answer differed from the oracle's, kept in the result.
const KEPT: usize = 3;

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "egraph-cypher-retrieve",
    about = "Ingest a dataset typed and scoped, then answer seeded retrieval requests and check them against the graph"
)]
struct Args {
    #[arg(long, value_enum)]
    engine: Engine,
    #[arg(long, value_enum, default_value_t = Dialect::Cypher)]
    dialect: Dialect,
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
    #[arg(long, default_value_t = 4)]
    threads: usize,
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
    dialect: &'static str,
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

async fn run(args: &Args) -> Result<usize> {
    let dataset = Dataset::read(&args.dataset)?;
    let mapping = Mapping {
        scope: Some(args.scope.clone()),
        ..Mapping::default()
    };
    let provider = Provider::open(args.engine, args.dialect, args.threads, mapping).await?;
    let before = loadavg();
    let started = Instant::now();
    provider.load(&dataset.graph).await?;
    let load = started.elapsed();
    let oracle = Reference::of(&dataset.graph);
    let mut kinds = Vec::new();
    for shape in Shape::ALL {
        let (mut times, mut equal, mut differing, mut size) = (Vec::new(), 0, Vec::new(), 0);
        let requests = oracle.sample(args.seed, shape, args.count);
        for request in &requests {
            let asked = Instant::now();
            let answer = provider.retrieve(request).await?;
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
    let name = args
        .dataset
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let dialect = match args.dialect {
        Dialect::Cypher => "cypher",
        Dialect::Gql => "gql",
    };
    let wrong = kinds.iter().map(|kind| kind.requests - kind.equal).sum();
    fs::create_dir_all(&args.out)?;
    fs::write(
        args.out.join(format!("{}-{dialect}-{name}.json", args.engine)),
        serde_json::to_string_pretty(&Outcome {
            schema: SCHEMA,
            engine: args.engine.name(),
            version: provider.version().to_owned(),
            dialect,
            dataset: name.to_owned(),
            scope: args.scope.to_string(),
            nodes: dataset.graph.nodes.len(),
            edges: dataset.graph.edges.len(),
            seed: args.seed,
            load_ms: millis(load),
            loadavg_before: before,
            loadavg_after: loadavg(),
            kinds,
        })?,
    )?;
    Ok(wrong)
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(&Args::parse()).await {
        Ok(0) => ExitCode::SUCCESS,
        Ok(wrong) => {
            writeln!(
                std::io::stderr(),
                "egraph-cypher-retrieve: {wrong} answers differ from the oracle"
            )
            .ok();
            ExitCode::FAILURE
        }
        Err(error) => {
            writeln!(std::io::stderr(), "egraph-cypher-retrieve: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
