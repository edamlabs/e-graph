//! `egraph-ontology`: an RDF ontology (OWL/RDF-XML, Turtle, N-Triples) as `graph.json` and `view.json`.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use egraph_sparql::error::Result;
use egraph_sparql::ontology::{convert, format};

/// Convert an ontology into the documents `egraph validate` and `egraph project` read.
#[derive(Debug, Parser)]
#[command(name = "egraph-ontology", version)]
struct Cli {
    /// The ontology file; its extension names the syntax (`owl`, `rdf`, `ttl`, `nt`).
    #[arg(long)]
    input: PathBuf,
    /// Where `graph.json` and `view.json` go.
    #[arg(long)]
    out: PathBuf,
}

fn run(cli: &Cli) -> Result<()> {
    let format = format(&cli.input)?;
    let start = Instant::now();
    let done = convert(BufReader::new(File::open(&cli.input)?), format)?;
    let converted = start.elapsed();
    fs::create_dir_all(&cli.out)?;
    fs::write(cli.out.join("graph.json"), serde_json::to_vec(&done.graph)?)?;
    fs::write(cli.out.join("view.json"), serde_json::to_vec(&done.view)?)?;
    eprintln!(
        "{} triples -> {} nodes, {} edges in {:.2}s; {} deprecated skipped, {} classes with several parents, \
         {} restrictions kept as edges, {} expressions dropped",
        done.triples,
        done.graph.nodes.len(),
        done.graph.edges.len(),
        converted.as_secs_f64(),
        done.deprecated,
        done.multiple,
        done.restrictions,
        done.dropped
    );
    Ok(())
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("egraph-ontology: {e}");
            ExitCode::FAILURE
        }
    }
}
