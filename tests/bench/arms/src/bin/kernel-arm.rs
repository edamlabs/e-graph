//! `kernel-arm`: the core's own algorithms as an arm of the benchmark harness (contract `bench/1`, see `tests/bench`).
//! It reads a Graphalytics dataset, runs one algorithm and writes `result.json` and `output.tsv`. A binary of the
//! bench crate rather than a subcommand of the product: the arm reads the same `kernel::algo` the product runs, and the
//! product's command line carries no bench.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use arms::arm::{OUTPUT, Report, SCHEMA};
use arms::graphalytics::Dataset;
use arms::model::Params;
use clap::Parser;
use kernel::algo::centrality::pagerank;
use kernel::algo::clustering::lcc;
use kernel::algo::community::{cdlp, louvain};
use kernel::algo::components::{scc, wcc};
use kernel::algo::layers::heights;
use kernel::algo::paths::sssp;
use kernel::algo::traversal::depths;
use kernel::algo::{Algorithm, Digraph};

/// What Graphalytics prints for a vertex a BFS never reaches.
const UNREACHED: &str = "9223372036854775807";

/// A failure as printed: stable code, then message.
struct Failure(&'static str, String);

/// The arguments of the contract.
#[derive(Debug, Parser)]
#[command(
    name = "kernel-arm",
    about = "Run one algorithm of the bench contract on the core's own implementation"
)]
struct Arm {
    /// A Graphalytics dataset directory: `<name>.v`, `<name>.e`, `<name>.properties`.
    #[arg(long)]
    dataset: PathBuf,
    #[arg(long)]
    algorithm: Algorithm,
    /// Where `result.json` and `output.tsv` are written.
    #[arg(long)]
    out: PathBuf,
    /// Accepted for the contract; the core's algorithms are single-threaded and the result says so.
    #[arg(long, default_value_t = 4)]
    threads: usize,
}

/// The dataset as the core reads it: vertex ids in file order, edges as positions into them with their weight, the
/// source vertex's position, and the damping and rounds its properties give.
struct Loaded {
    ids: Vec<u64>,
    edges: Vec<(usize, usize, f64)>,
    source: Option<usize>,
    params: Params,
}

fn io(path: &Path, e: &dyn std::fmt::Display) -> Failure {
    Failure("io", format!("{}: {e}", path.display()))
}

/// The dataset of `dir` through the one reader of the bench, `arms::graphalytics::Dataset`.
fn load(dir: &Path, algorithm: Algorithm, threads: usize) -> Result<Loaded, Failure> {
    let dataset = Dataset::read(dir).map_err(|e| Failure("dataset", e.to_string()))?;
    let params = dataset.params(algorithm, threads);
    let bad = |what: &str| Failure("parse", format!("{}: {what:?}", dir.display()));
    let ids = dataset
        .graph
        .nodes
        .iter()
        .map(|node| node.id.parse::<u64>().map_err(|_| bad(&node.id)))
        .collect::<Result<Vec<u64>, Failure>>()?;
    let index: HashMap<&str, usize> = dataset
        .graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let at = |id: &str| index.get(id).copied().ok_or_else(|| bad(id));
    let edges = dataset
        .graph
        .edges
        .iter()
        .map(|edge| Ok((at(&edge.from)?, at(&edge.to)?, edge.weight)))
        .collect::<Result<Vec<(usize, usize, f64)>, Failure>>()?;
    let edges = if dataset.directed {
        edges
    } else {
        edges.iter().flat_map(|&(a, b, w)| [(a, b, w), (b, a, w)]).collect()
    };
    let source = params.source.as_deref().and_then(|id| index.get(id).copied());
    Ok(Loaded {
        ids,
        edges,
        source,
        params,
    })
}

/// Peak resident set of this process, from the OS.
fn peak_rss_kb() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:"))
                .and_then(|v| v.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(0)
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// One value per vertex, in vertex position order, or why the core cannot run the algorithm. A label names a vertex
/// by its id, as Graphalytics writes it.
fn run(algorithm: Algorithm, graph: &Digraph, loaded: &Loaded) -> Result<Vec<String>, String> {
    let text = |values: Vec<f64>| values.iter().map(ToString::to_string).collect();
    let ids = |labels: Vec<usize>| labels.iter().map(|&l| loaded.ids[l].to_string()).collect();
    let source = || {
        loaded
            .source
            .ok_or_else(|| format!("the dataset names no {algorithm} source vertex"))
    };
    match algorithm {
        Algorithm::Scc => Ok(scc(graph).of.iter().map(ToString::to_string).collect()),
        Algorithm::Wcc => Ok(ids(wcc(graph))),
        Algorithm::Layers => Ok(heights(graph, &scc(graph)).iter().map(ToString::to_string).collect()),
        Algorithm::Bfs => source().map(|s| {
            depths(graph, s)
                .iter()
                .map(|d| d.map_or_else(|| UNREACHED.to_owned(), |h| h.to_string()))
                .collect()
        }),
        Algorithm::Sssp => source().map(|s| text(sssp(graph, s))),
        Algorithm::Pagerank => Ok(text(pagerank(graph, loaded.params.damping, loaded.params.iterations))),
        Algorithm::Cdlp => Ok(ids(cdlp(graph, loaded.params.iterations))),
        Algorithm::Lcc => Ok(text(lcc(graph))),
        Algorithm::Louvain => Ok(ids(louvain(graph))),
    }
}

impl Arm {
    /// Run the arm: load, project, algorithm, each timed apart, then the two files.
    fn run(&self) -> Result<(), Failure> {
        let name = self
            .dataset
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        let started = Instant::now();
        let loaded = load(&self.dataset, self.algorithm, self.threads)?;
        let load_ms = ms(started);
        let started = Instant::now();
        let graph = Digraph::weighted(loaded.ids.len(), loaded.edges.iter().copied());
        let project_ms = ms(started);
        let started = Instant::now();
        let values = run(self.algorithm, &graph, &loaded);
        let algorithm_ms = ms(started);
        fs::create_dir_all(&self.out).map_err(|e| io(&self.out, &e))?;
        let path = self.out.join(OUTPUT);
        let written = values.as_ref().ok().map(|values| {
            let mut order: Vec<usize> = (0..loaded.ids.len()).collect();
            order.sort_unstable_by_key(|&i| loaded.ids[i]);
            File::create(&path).map(BufWriter::new).and_then(|mut file| {
                order
                    .iter()
                    .try_for_each(|&i| writeln!(file, "{}\t{}", loaded.ids[i], values[i]))
                    .and_then(|()| file.flush())
            })
        });
        written.transpose().map_err(|e| io(&path, &e))?;
        let result = Report {
            schema: SCHEMA,
            arm: "egraph".to_owned(),
            engine: "kernel",
            version: env!("CARGO_PKG_VERSION").to_owned(),
            algorithm: self.algorithm.name(),
            dataset: name,
            threads: 1,
            load_ms,
            project_ms,
            algorithm_ms,
            rss_kb: Some(peak_rss_kb()),
            output: values.is_ok().then_some(OUTPUT),
            unsupported: values.is_err().then_some(true),
            notes: Some(
                values
                    .err()
                    .unwrap_or_else(|| format!("single-threaded; asked {} threads", self.threads)),
            ),
        };
        let json = serde_json::to_string_pretty(&result).map_err(|e| Failure("serialize", e.to_string()))?;
        let path = self.out.join("result.json");
        fs::write(&path, json).map_err(|e| io(&path, &e))
    }
}

fn main() -> ExitCode {
    match Arm::parse().run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(code, message)) => {
            writeln!(std::io::stderr(), "{code}: {message}").ok();
            ExitCode::FAILURE
        }
    }
}
