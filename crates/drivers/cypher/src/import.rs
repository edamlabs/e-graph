//! `egraph-cypher-import`: the ingest race of the Cypher family, one engine over one load path, a number of runs.

use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use egraph_core::model::graph::Graph;
use egraph_cypher::error::{Error, Result};
use egraph_cypher::graphalytics::Dataset;
use egraph_cypher::ingest::{Load, Measured, Race};
use egraph_cypher::model::Engine;
use egraph_naming::Scope;
use serde::Serialize;

const SCHEMA: &str = "ingest/1";

/// The command line.
#[derive(Debug, Parser)]
#[command(
    name = "egraph-cypher-import",
    about = "Time one engine's ingest of a typed graph, over the Bolt driver or the engine's own importer"
)]
struct Args {
    #[arg(long, value_enum)]
    engine: Engine,
    #[arg(long, value_enum)]
    load: Load,
    /// A Graphalytics directory with `.vlabel` and `.etype` sidecars, or a `graph/0.1` file.
    #[arg(long)]
    dataset: PathBuf,
    /// What the import owns in the store.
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
    #[arg(long, default_value_t = 4)]
    threads: usize,
    /// Read the whole graph back and compare it, instead of counting each label and type.
    #[arg(long)]
    full: bool,
}

/// The result file.
#[derive(Debug, Serialize)]
struct Outcome<'a> {
    schema: &'static str,
    engine: &'static str,
    load: &'static str,
    dataset: &'a str,
    scope: &'a str,
    nodes: usize,
    edges: usize,
    runs: Vec<Measured>,
    errors: Vec<String>,
}

fn graph(args: &Args) -> Result<(String, Graph)> {
    let named = if args.dataset.is_dir() {
        args.dataset.file_name()
    } else {
        args.dataset.file_stem()
    };
    let name = named
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| Error::Dataset(format!("{} has no name", args.dataset.display())))?
        .to_owned();
    if args.dataset.is_dir() {
        Ok((name, Dataset::read(&args.dataset)?.graph))
    } else {
        Ok((
            name,
            serde_json::from_reader(BufReader::new(File::open(&args.dataset)?))?,
        ))
    }
}

async fn run(args: &Args) -> Result<usize> {
    let (name, graph) = graph(args)?;
    fs::create_dir_all(&args.work)?;
    fs::create_dir_all(&args.out)?;
    let race = Race {
        graph: &graph,
        scope: args.scope.clone(),
        work: &args.work,
        threads: args.threads,
        full: args.full,
    };
    let (mut runs, mut errors) = (Vec::new(), Vec::new());
    for at in 1..=args.runs {
        match race.run(args.engine, args.load).await {
            Ok(measured) => {
                writeln!(
                    std::io::stderr(),
                    "{} {} {name} run {at}: {:.0} ms, load {}",
                    args.engine,
                    args.load.name(),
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
        args.out
            .join(format!("{}-{}-{name}.json", args.engine, args.load.name())),
        serde_json::to_string_pretty(&Outcome {
            schema: SCHEMA,
            engine: args.engine.name(),
            load: args.load.name(),
            dataset: &name,
            scope: args.scope.as_str(),
            nodes: graph.nodes.len(),
            edges: graph.edges.len(),
            runs,
            errors,
        })?,
    )?;
    Ok(found)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args).await {
        Ok(found) if found == args.runs => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            writeln!(std::io::stderr(), "egraph-cypher-import: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
