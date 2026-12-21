//! `egraph-sparql-import`: the ingest race of the SPARQL family, one engine over one load path, a number of runs.

use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use egraph_core::model::annotation::{Annotations, Values};
use egraph_core::model::graph::Graph;
use egraph_naming::Scope;
use egraph_sparql::bank::Engine;
use egraph_sparql::dataset;
use egraph_sparql::error::{Error, Result};
use egraph_sparql::ingest::{Load, Measured, Race};
use serde::Serialize;

const SCHEMA: &str = "ingest/1";

/// Time one store's load of a typed graph, over its current path or its own file loader.
#[derive(Debug, Parser)]
#[command(name = "egraph-sparql-import", version)]
struct Cli {
    #[arg(long, value_enum)]
    engine: Engine,
    #[arg(long, value_enum)]
    load: Load,
    /// A Graphalytics directory with `.vlabel` and `.etype` sidecars, or a `graph/0.1` file.
    #[arg(long)]
    dataset: PathBuf,
    /// What the import owns in the store: its named graph.
    #[arg(long, default_value = "bench")]
    scope: Scope,
    #[arg(long, default_value_t = 3)]
    runs: usize,
    /// Where each run keeps its files; emptied after it.
    #[arg(long)]
    work: PathBuf,
    /// Where the result is written.
    #[arg(long)]
    out: PathBuf,
    /// Read the whole graph back and compare it, instead of counting each class and predicate.
    #[arg(long)]
    full: bool,
}

#[derive(Debug, Serialize)]
struct Outcome<'a> {
    schema: &'static str,
    engine: &'static str,
    load: &'static str,
    dataset: &'a str,
    scope: &'a str,
    nodes: usize,
    edges: usize,
    /// What the RDF form has no term for, dropped before the load so that the read-back can equal the graph.
    carried_only: bool,
    runs: Vec<Measured>,
    errors: Vec<String>,
}

/// The graph as the RDF form carries it: no node traits, signals, intrinsics, namespaces or annotations.
fn carried(mut graph: Graph) -> Graph {
    graph.nodes.iter_mut().for_each(|node| node.traits = Values::default());
    graph.signals.clear();
    graph.intrinsics = None;
    graph.namespaces.clear();
    graph.annotations = Annotations::default();
    graph.annotation_errors.clear();
    graph
}

fn graph(cli: &Cli) -> Result<(String, Graph)> {
    let named = if cli.dataset.is_dir() {
        cli.dataset.file_name()
    } else {
        cli.dataset.file_stem()
    };
    let name = named
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| Error::Dataset(format!("{} has no name", cli.dataset.display())))?
        .to_owned();
    if cli.dataset.is_dir() {
        Ok((name, dataset::read(&cli.dataset)?.graph()))
    } else {
        Ok((
            name,
            serde_json::from_reader(BufReader::new(File::open(&cli.dataset)?))?,
        ))
    }
}

fn run(cli: &Cli) -> Result<usize> {
    let (name, graph) = graph(cli)?;
    let graph = carried(graph);
    fs::create_dir_all(&cli.work)?;
    fs::create_dir_all(&cli.out)?;
    let race = Race {
        graph: &graph,
        scope: cli.scope.clone(),
        work: &cli.work,
        full: cli.full,
    };
    let (mut runs, mut errors) = (Vec::new(), Vec::new());
    for at in 1..=cli.runs {
        match race.run(cli.engine, cli.load) {
            Ok(measured) => {
                writeln!(
                    std::io::stderr(),
                    "{} {} {name} run {at}: {:.0} ms, load {}",
                    cli.engine.name(),
                    cli.load.name(),
                    measured.total_ms,
                    measured.load_average
                )?;
                runs.push(measured);
            }
            Err(error) => {
                writeln!(std::io::stderr(), "run {at} failed: {error}")?;
                errors.push(error.to_string());
            }
        }
    }
    let found = runs.len();
    fs::write(
        cli.out
            .join(format!("{}-{}-{name}.json", cli.engine.name(), cli.load.name())),
        serde_json::to_string_pretty(&Outcome {
            schema: SCHEMA,
            engine: cli.engine.name(),
            load: cli.load.name(),
            dataset: &name,
            scope: cli.scope.as_str(),
            nodes: graph.nodes.len(),
            edges: graph.edges.len(),
            carried_only: true,
            runs,
            errors,
        })?,
    )?;
    Ok(found)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(found) if found == cli.runs => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            writeln!(std::io::stderr(), "egraph-sparql-import: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
