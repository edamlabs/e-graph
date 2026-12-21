//! What every arm writes, whichever system it measures: a `bench/1` result and the output beside it.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::error::Result;
use crate::graphalytics::Dataset;
use crate::model::{Algorithm, Output, Value};

pub const SCHEMA: &str = "bench/1";
const RESULT: &str = "result.json";
/// The depth Graphalytics gives a vertex a search never reaches.
pub const UNREACHED: i64 = i64::MAX;
pub const OUTPUT: &str = "output.tsv";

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

/// A duration in the milliseconds a result carries.
#[must_use]
pub fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Every vertex of the dataset in the output: the engines return only what a search reached, Graphalytics lists
/// the rest as unreached (`i64::MAX` hops, an infinite distance).
#[must_use]
pub fn complete(algorithm: Algorithm, dataset: &Dataset, mut output: Output) -> Output {
    let unreached = match algorithm {
        Algorithm::Bfs => Some(Value::Int(UNREACHED)),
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

/// Writes `result.json`, and `output.tsv` when the arm has an output.
///
/// # Errors
/// A file cannot be written.
pub fn write(out: &Path, report: Report, output: Option<&Output>) -> Result<Report> {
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
