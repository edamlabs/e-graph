//! `egraph bench-arm`: the core's own algorithms as an arm of the benchmark harness (contract `bench/1`, see
//! `tools/bench`). It reads a Graphalytics dataset, runs one algorithm and writes `result.json` and `output.tsv`.
//! A subcommand rather than a second binary: one release build serves every other `make` target, and the arm reads
//! the same crates the product runs.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::{Args, ValueEnum};
use egraph_core::algo::Digraph;
use serde::Serialize;

use crate::Failure;

/// What Graphalytics prints for a vertex a BFS never reaches.
const UNREACHED: &str = "9223372036854775807";

/// The algorithms of the contract; the core runs a few of them.
#[derive(Debug, Clone, Copy, ValueEnum)]
#[value(rename_all = "lower")]
pub enum Algorithm {
    Bfs,
    Scc,
    Wcc,
    Pagerank,
    Cdlp,
    Louvain,
    Layers,
    Sssp,
    Lcc,
}

impl Algorithm {
    fn name(self) -> String {
        self.to_possible_value().map_or_default(|v| v.get_name().to_owned())
    }
}

/// The arguments of the contract.
#[derive(Debug, Args)]
pub struct Arm {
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

/// `result.json` of `bench/1`.
#[derive(Debug, Serialize)]
struct Report {
    schema: &'static str,
    arm: &'static str,
    engine: &'static str,
    version: &'static str,
    algorithm: String,
    dataset: String,
    threads: usize,
    load_ms: f64,
    project_ms: f64,
    algorithm_ms: f64,
    rss_kb: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unsupported: bool,
    notes: String,
}

/// The dataset as read: vertex ids in file order, edges as positions into them, the source vertex's position.
struct Loaded {
    ids: Vec<u64>,
    edges: Vec<(usize, usize)>,
    source: Option<usize>,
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
            Ok((
                at(tokens.next().unwrap_or_default(), line)?,
                at(tokens.next().unwrap_or_default(), line)?,
            ))
        })
        .collect::<Result<Vec<(usize, usize)>, Failure>>()?;
    let edges = if directed {
        edges
    } else {
        edges.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).collect()
    };
    let source = ["bfs", "sssp"]
        .iter()
        .find_map(|algorithm| property(&properties, name, &format!("{algorithm}.source-vertex")))
        .and_then(|v| v.parse::<u64>().ok())
        .and_then(|id| index.get(&id).copied());
    Ok(Loaded { ids, edges, source })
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

/// One value per vertex, in vertex position order, or why the core cannot run the algorithm.
fn run(algorithm: Algorithm, graph: &Digraph, source: Option<usize>) -> Result<Vec<String>, String> {
    match algorithm {
        Algorithm::Scc => Ok(graph.components().of.iter().map(ToString::to_string).collect()),
        Algorithm::Layers => Ok(graph
            .components()
            .heights(graph)
            .iter()
            .map(ToString::to_string)
            .collect()),
        Algorithm::Bfs => source
            .ok_or_else(|| "the dataset names no bfs source vertex".to_owned())
            .map(|s| {
                graph
                    .depths(s)
                    .iter()
                    .map(|d| d.map_or_else(|| UNREACHED.to_owned(), |h| h.to_string()))
                    .collect()
            }),
        other => Err(format!(
            "the core has no {} yet: it arrives in-house through TODO_strategies",
            other.name()
        )),
    }
}

impl Arm {
    /// Run the arm: load, project, algorithm, each timed apart, then the two files.
    pub fn run(&self) -> Result<(), Failure> {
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
        let graph = Digraph::new(loaded.ids.len(), loaded.edges.iter().copied());
        let project_ms = ms(started);
        let started = Instant::now();
        let values = run(self.algorithm, &graph, loaded.source);
        let algorithm_ms = ms(started);
        fs::create_dir_all(&self.out).map_err(|e| io(&self.out, &e))?;
        let path = self.out.join("output.tsv");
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
            schema: "bench/1",
            arm: "egraph",
            engine: "egraph-core",
            version: env!("CARGO_PKG_VERSION"),
            algorithm: self.algorithm.name(),
            dataset: name,
            threads: 1,
            load_ms,
            project_ms,
            algorithm_ms,
            rss_kb: peak_rss_kb(),
            output: values.is_ok().then_some("output.tsv"),
            unsupported: values.is_err(),
            notes: values
                .err()
                .unwrap_or_else(|| format!("single-threaded; asked {} threads", self.threads)),
        };
        let json = serde_json::to_string_pretty(&result).map_err(|e| Failure("serialize", e.to_string()))?;
        let path = self.out.join("result.json");
        fs::write(&path, json).map_err(|e| io(&path, &e))
    }
}
