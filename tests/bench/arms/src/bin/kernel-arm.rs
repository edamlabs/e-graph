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
use clap::Parser;
use kernel::algo::centrality::pagerank;
use kernel::algo::clustering::lcc;
use kernel::algo::community::cdlp;
use kernel::algo::components::{scc, wcc};
use kernel::algo::layers::heights;
use kernel::algo::paths::sssp;
use kernel::algo::traversal::depths;
use kernel::algo::{Algorithm, Digraph};

/// The damping and the round count when a dataset's properties name none: the bench contract's defaults.
const DAMPING: f64 = 0.85;
const ROUNDS: u32 = 20;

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

/// The dataset as read: vertex ids in file order, edges as positions into them with their weight (1 when the file
/// has none), the source vertex's position, and the rounds and damping its properties give.
struct Loaded {
    ids: Vec<u64>,
    edges: Vec<(usize, usize, f64)>,
    source: Option<usize>,
    damping: f64,
    pagerank_rounds: u32,
    cdlp_rounds: u32,
}

fn io(path: &Path, e: &dyn std::fmt::Display) -> Failure {
    Failure("io", format!("{}: {e}", path.display()))
}

fn bad(path: &Path, line: &str) -> Failure {
    Failure("parse", format!("{}: {line:?}", path.display()))
}

/// The value of `graph.<name>.<key>` in a Graphalytics properties file.
fn property<'a>(text: &'a str, name: &str, key: &str) -> Option<&'a str> {
    let wanted = format!("graph.{name}.{key}");
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| k.trim() == wanted)
        .map(|(_, v)| v.trim())
}

fn load(dir: &Path) -> Result<Loaded, Failure> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let read = |ext: &str| {
        let path = dir.join(format!("{name}.{ext}"));
        fs::read_to_string(&path).map_err(|e| io(&path, &e))
    };
    let properties = read("properties")?;
    let directed = property(&properties, name, "directed").is_none_or(|v| v == "true");
    let vertex_path = dir.join(format!("{name}.v"));
    let ids = read("v")?
        .split_ascii_whitespace()
        .map(|t| t.parse::<u64>().map_err(|_| bad(&vertex_path, t)))
        .collect::<Result<Vec<u64>, Failure>>()?;
    let index: HashMap<u64, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let edge_path = dir.join(format!("{name}.e"));
    let at = |t: &str, line: &str| {
        t.parse::<u64>()
            .ok()
            .and_then(|id| index.get(&id).copied())
            .ok_or_else(|| bad(&edge_path, line))
    };
    let edges = read("e")?
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut tokens = line.split_ascii_whitespace();
            let (from, to) = (
                at(tokens.next().unwrap_or_default(), line)?,
                at(tokens.next().unwrap_or_default(), line)?,
            );
            let weight = tokens
                .next()
                .map(|t| t.parse::<f64>().map_err(|_| bad(&edge_path, line)))
                .transpose()?
                .unwrap_or(1.0);
            Ok((from, to, weight))
        })
        .collect::<Result<Vec<(usize, usize, f64)>, Failure>>()?;
    let edges = if directed {
        edges
    } else {
        edges.iter().flat_map(|&(a, b, w)| [(a, b, w), (b, a, w)]).collect()
    };
    let number = |key: &str| property(&properties, name, key);
    let source = ["bfs", "sssp"]
        .iter()
        .find_map(|algorithm| property(&properties, name, &format!("{algorithm}.source-vertex")))
        .and_then(|v| v.parse::<u64>().ok())
        .and_then(|id| index.get(&id).copied());
    Ok(Loaded {
        ids,
        edges,
        source,
        damping: number("pr.damping-factor")
            .and_then(|v| v.parse().ok())
            .unwrap_or(DAMPING),
        pagerank_rounds: number("pr.num-iterations")
            .and_then(|v| v.parse().ok())
            .unwrap_or(ROUNDS),
        cdlp_rounds: number("cdlp.max-iterations")
            .and_then(|v| v.parse().ok())
            .unwrap_or(ROUNDS),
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
        Algorithm::Sssp => source().map(|s| {
            let weight: HashMap<(usize, usize), f64> = loaded.edges.iter().map(|&(a, b, w)| ((a, b), w)).collect();
            text(sssp(graph, |a, b| weight[&(a, b)], s))
        }),
        Algorithm::Pagerank => Ok(text(pagerank(graph, loaded.damping, loaded.pagerank_rounds))),
        Algorithm::Cdlp => Ok(ids(cdlp(graph, loaded.cdlp_rounds))),
        Algorithm::Lcc => Ok(text(lcc(graph))),
        Algorithm::Louvain => Err("the core has no louvain yet: TODO_algorithms step 4".to_owned()),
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
        let loaded = load(&self.dataset)?;
        let load_ms = ms(started);
        let started = Instant::now();
        let graph = Digraph::new(loaded.ids.len(), loaded.edges.iter().map(|&(a, b, _)| (a, b)));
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
