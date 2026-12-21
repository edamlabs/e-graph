//! The bench arm: one dataset, one engine, one algorithm, a `bench/1` result.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use egraph_naming::{Mode, Scope};
use serde_json::{Value, json};

use crate::algo;
use crate::bank::{ARM, Algorithm, BENCH_SCHEMA, Engine, UNREACHED};
use crate::dataset::{self, Dataset};
use crate::engine::fuseki::FusekiStore;
use crate::engine::memory::MemoryStore;
use crate::engine::qlever::QleverStore;
use crate::error::{Error, Result};
use crate::mapping::Mapping;
use crate::rdf;
use crate::store::Triplestore;

/// What an arm run needs.
#[derive(Debug, Clone)]
pub struct Run {
    pub engine: Engine,
    pub dataset: PathBuf,
    pub algorithm: Algorithm,
    pub out: PathBuf,
    pub threads: usize,
    /// How the graph is written: the bench measures `Flat`.
    pub mode: Mode,
    /// What a typed ingest owns in the store; typed needs it, flat ignores it.
    pub scope: Option<Scope>,
    /// Where container files and `*.cid` records live.
    pub work: PathBuf,
}

/// Open the engine of `kind`; a container engine starts its container here.
///
/// # Errors
/// The engine could not start.
pub fn open(kind: Engine, work: &Path) -> Result<Box<dyn Triplestore>> {
    let records = work.join("records");
    Ok(match kind {
        Engine::Oxigraph => Box::new(MemoryStore::open()?),
        Engine::Fuseki => Box::new(FusekiStore::open(&records)?),
        Engine::Qlever => Box::new(QleverStore::open(&work.join("qlever"), &records)?),
    })
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn order(vertex: &str) -> Result<u64> {
    vertex
        .parse()
        .map_err(|_| Error::Dataset(format!("vertex `{vertex}` is not an integer id")))
}

fn write(out: &Path, result: &Value, tsv: Option<&str>) -> Result<()> {
    fs::create_dir_all(out)?;
    tsv.iter().try_for_each(|tsv| fs::write(out.join("output.tsv"), tsv))?;
    fs::write(out.join("result.json"), serde_json::to_string_pretty(result)?)?;
    Ok(())
}

/// Run the arm and write `result.json` (and `output.tsv` when the algorithm has a SPARQL form).
///
/// # Errors
/// The dataset, the engine or the output failed.
pub fn run(run: &Run) -> Result<()> {
    let data: Dataset = dataset::read(&run.dataset)?;
    let base = json!({
        "schema": BENCH_SCHEMA, "arm": ARM, "engine": run.engine.name(), "algorithm": run.algorithm.name(),
        "dataset": data.name, "threads": run.threads,
    });
    if run.algorithm != Algorithm::Bfs {
        let mut result = base;
        result["version"] = json!(run.engine.name());
        result["unsupported"] = json!(true);
        result["notes"] = json!("SPARQL 1.1 has no form of this algorithm: no iteration, no aggregation over paths");
        return write(&run.out, &result, None);
    }
    let source = data
        .source
        .clone()
        .ok_or_else(|| Error::Dataset("the properties name no bfs source vertex".into()))?;
    let mut store = open(run.engine, &run.work)?;

    let project = Instant::now();
    let mapping = Mapping {
        scope: run.scope.clone(),
        ..Mapping::new(run.mode)
    };
    let triples = rdf::held(rdf::encode(&data.graph(), &mapping)?);
    let project_ms = millis(project);
    let load = Instant::now();
    rdf::put(store.as_mut(), triples, &mapping)?;
    let load_ms = millis(load);

    let search = Instant::now();
    let depth = algo::bfs(
        store.as_ref(),
        mapping.graph()?.as_deref(),
        &source,
        data.directed,
        &data.vertices,
    )?;
    let algorithm_ms = millis(search);

    let mut rows = data
        .vertices
        .iter()
        .map(|v| Ok((order(v)?, v, depth[v])))
        .collect::<Result<Vec<_>>>()?;
    rows.sort_unstable_by_key(|(n, _, _)| *n);
    let tsv = rows
        .iter()
        .map(|(_, v, d)| format!("{v}\t{d}\n"))
        .collect::<Vec<_>>()
        .concat();
    let reached = rows.iter().filter(|(_, _, d)| *d != UNREACHED).count();
    let mut result = base;
    result["version"] = json!(store.version());
    result["load_ms"] = json!(load_ms);
    result["project_ms"] = json!(project_ms);
    result["algorithm_ms"] = json!(algorithm_ms);
    result["rss_kb"] = json!(store.rss_kb());
    result["output"] = json!("output.tsv");
    result["notes"] = json!(format!(
        "project_ms is graph to RDF triples; load_ms is the engine's bulk path (qlever: N-Triples, qlever-index and \
         server start); algorithm_ms is client-driven BFS, one SELECT per level over the frontier ({reached} reached); \
         rss_kb is the engine's: this process peak for oxigraph, container usage for qlever and fuseki; unreached = {UNREACHED}"
    ));
    write(&run.out, &result, Some(&tsv))
}
