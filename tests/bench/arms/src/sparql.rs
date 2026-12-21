//! The SPARQL family as bench arms: the drivers load the dataset into a triple store, and the one algorithm SPARQL can
//! say, breadth-first depth, is driven by the client over the store's own `select` (the statements are the bank of
//! [`crate::algo::traversal::sparql`]).

pub mod ingest;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use port::mode::Mode;
use port::scope::Scope;
use sparql::bank::{self, Engine};
use sparql::engine::open;
use sparql::ingest::rdf;
use sparql::mapping::Mapping;
use sparql::store::Triplestore;

use crate::algo::traversal::sparql::SparqlTraversalStatement;
use crate::arm::{self, OUTPUT, Report, SCHEMA, UNREACHED};
use crate::error::{Error, Result};
use crate::graphalytics::Dataset;
use crate::model::{Algorithm, Output, Value};

/// The frontier ids sent per statement.
const CHUNK: usize = 5_000;
/// The name of the arm in `result.json`.
const ARM: &str = "sparql";

/// The arm's command line.
#[derive(Debug, Parser)]
#[command(
    name = "sparql-arm",
    about = "Load a Graphalytics dataset into a triple store and run one algorithm over it"
)]
pub struct Args {
    #[arg(long, value_enum)]
    pub engine: Engine,
    /// The directory of `<name>.v`, `<name>.e` and `<name>.properties`.
    #[arg(long)]
    pub dataset: PathBuf,
    #[arg(long, value_enum)]
    pub algorithm: Algorithm,
    #[arg(long)]
    pub out: PathBuf,
    /// Recorded in the result; the engines manage their own threads.
    #[arg(long, default_value_t = 1)]
    pub threads: usize,
    /// How the graph is written: `flat` is what the bench measures, `typed` adds real classes and predicates.
    #[arg(long, default_value_t = Mode::Flat)]
    pub mode: Mode,
    /// What a typed ingest owns in the store (its named graph); typed needs it, flat ignores it.
    #[arg(long)]
    pub scope: Option<Scope>,
    /// Container files and `*.cid` records.
    #[arg(long, default_value = "target/sparql")]
    pub work: PathBuf,
}

fn values(ids: &[&str]) -> String {
    ids.iter()
        .map(|id| format!("<{}>", bank::node_iri(id)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn select(
    store: &dyn Triplestore,
    statement: SparqlTraversalStatement,
    slot: &str,
    dataset: Option<&str>,
) -> Result<Vec<sparql::store::Row>> {
    Ok(store.select(&bank::bound(statement.text(), slot, dataset))?)
}

/// The depth of every vertex from `source` in the graph `dataset` (a scope's named graph, or the store's default):
/// `UNREACHED` when the search never gets there.
///
/// # Errors
/// The store failed a statement.
pub fn bfs(
    store: &dyn Triplestore,
    dataset: Option<&str>,
    source: &str,
    directed: bool,
    vertices: &[String],
) -> Result<HashMap<String, i64>> {
    let step = if directed {
        SparqlTraversalStatement::Step
    } else {
        SparqlTraversalStatement::StepUndirected
    };
    let mut depth: HashMap<String, i64> = HashMap::from([(source.to_owned(), 0)]);
    let mut frontier = vec![source.to_owned()];
    let mut level = 0;
    while !frontier.is_empty() {
        level += 1;
        let mut next = Vec::new();
        for chunk in frontier.chunks(CHUNK) {
            let ids: Vec<&str> = chunk.iter().map(String::as_str).collect();
            for row in select(store, step, &values(&ids), dataset)? {
                if let Some(id) = row.get("id").filter(|id| !depth.contains_key(*id)) {
                    depth.insert(id.clone(), level);
                    next.push(id.clone());
                }
            }
        }
        frontier = next;
    }
    Ok(vertices
        .iter()
        .map(|v| (v.clone(), depth.get(v).copied().unwrap_or(UNREACHED)))
        .collect())
}

/// The vertices reachable from `source` by any number of edges, source included: one property-path query.
///
/// # Errors
/// The store failed the statement.
pub fn reach(store: &dyn Triplestore, dataset: Option<&str>, source: &str) -> Result<Vec<String>> {
    let slot = format!("<{}>", bank::node_iri(source));
    let mut ids: Vec<String> = select(store, SparqlTraversalStatement::Reach, &slot, dataset)?
        .into_iter()
        .filter_map(|mut row| row.remove("id"))
        .collect();
    ids.sort();
    Ok(ids)
}

fn millis(since: Instant) -> f64 {
    arm::millis(since.elapsed())
}

/// Runs the arm and writes `result.json` (and `output.tsv` when the algorithm has a SPARQL form).
///
/// # Errors
/// The dataset, the engine or the output cannot be read or written.
pub fn arm(args: &Args) -> Result<Report> {
    let dataset = Dataset::read(&args.dataset)?;
    let mut report = Report {
        schema: SCHEMA,
        arm: ARM.to_owned(),
        engine: args.engine.name(),
        version: args.engine.name().to_owned(),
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
    if args.algorithm != Algorithm::Bfs {
        report.unsupported = Some(true);
        report.notes =
            Some("SPARQL 1.1 has no form of this algorithm: no iteration, no aggregation over paths".to_owned());
        return arm::write(&args.out, report, None);
    }
    let source = dataset
        .params(args.algorithm, args.threads)
        .source
        .ok_or(Error::Source {
            algorithm: args.algorithm,
        })?;
    let mut store = open(args.engine, &args.work)?;

    let project = Instant::now();
    let mapping = Mapping {
        scope: args.scope.clone(),
        ..Mapping::new(args.mode)
    };
    let triples = rdf::held(rdf::encode(&dataset.graph, &mapping)?);
    report.project_ms = millis(project);
    let load = Instant::now();
    rdf::put(store.as_mut(), triples, &mapping)?;
    report.load_ms = millis(load);

    let vertices: Vec<String> = dataset.graph.nodes.iter().map(|node| node.id.clone()).collect();
    let search = Instant::now();
    let depth = bfs(
        store.as_ref(),
        mapping.graph()?.as_deref(),
        &source,
        dataset.directed,
        &vertices,
    )?;
    report.algorithm_ms = millis(search);

    let output: Output = depth.into_iter().map(|(id, hops)| (id, Value::Int(hops))).collect();
    let reached = output.values().filter(|value| **value != Value::Int(UNREACHED)).count();
    report.version = store.version();
    report.rss_kb = Some(store.rss_kb()).filter(|kb| *kb > 0);
    report.output = Some(OUTPUT);
    report.notes = Some(format!(
        "project_ms is graph to RDF triples; load_ms is the engine's bulk path (qlever: N-Triples, qlever-index and \
         server start); algorithm_ms is client-driven BFS, one SELECT per level over the frontier ({reached} reached); \
         rss_kb is the engine's: this process peak for oxigraph, container usage for qlever and fuseki; unreached = {UNREACHED}"
    ));
    arm::write(&args.out, report, Some(&output))
}
