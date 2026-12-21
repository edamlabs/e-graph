//! `egraph-sparql-arm`: the SPARQL arm of the bench (`bench/1`).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use egraph_naming::{Mode, Scope};
use egraph_sparql::arm::{Run, run};
use egraph_sparql::bank::{Algorithm, Engine};

/// Load a Graphalytics dataset into a triple store and run one algorithm over it.
#[derive(Debug, Parser)]
#[command(name = "egraph-sparql-arm", version)]
struct Cli {
    #[arg(long, value_enum)]
    engine: Engine,
    /// The directory of `<name>.v`, `<name>.e` and `<name>.properties`.
    #[arg(long)]
    dataset: PathBuf,
    #[arg(long, value_enum)]
    algorithm: Algorithm,
    #[arg(long)]
    out: PathBuf,
    /// Recorded in the result; the engines manage their own threads.
    #[arg(long, default_value_t = 1)]
    threads: usize,
    /// How the graph is written: `flat` is what the bench measures, `typed` adds real classes and predicates.
    #[arg(long, default_value_t = Mode::Flat)]
    mode: Mode,
    /// What a typed ingest owns in the store (its named graph); typed needs it, flat ignores it.
    #[arg(long)]
    scope: Option<Scope>,
    /// Container files and `*.cid` records.
    #[arg(long, default_value = "target/sparql")]
    work: PathBuf,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = run(&Run {
        engine: cli.engine,
        dataset: cli.dataset,
        algorithm: cli.algorithm,
        out: cli.out,
        threads: cli.threads,
        mode: cli.mode,
        scope: cli.scope,
        work: cli.work,
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("egraph-sparql-arm: {e}");
            ExitCode::FAILURE
        }
    }
}
