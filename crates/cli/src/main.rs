//! `egraph` binary: the only place that reads and writes files around the core.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use egraph_core::model::graph::Graph;
use egraph_core::model::view::{Cut, View};
use serde::de::DeserializeOwned;

/// Validate and project egraph documents.
#[derive(Debug, Parser)]
#[command(name = "egraph", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check a graph against its view.
    Validate {
        #[arg(long)]
        graph: PathBuf,
        #[arg(long)]
        view: PathBuf,
    },
    /// Write the projection of a graph through its view.
    Project {
        #[arg(long)]
        graph: PathBuf,
        #[arg(long)]
        view: PathBuf,
        #[arg(long)]
        cut: Option<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
}

/// A failure as printed: stable code, then message.
struct Failure(&'static str, String);

fn read<T: DeserializeOwned>(path: &Path) -> Result<T, Failure> {
    let text = fs::read_to_string(path).map_err(|e| Failure("io", format!("{}: {e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| Failure("parse", format!("{}: {e}", path.display())))
}

fn run(command: Command) -> Result<(), Failure> {
    let core = |e: egraph_core::error::Error| Failure(e.code.as_str(), e.message);
    match command {
        Command::Validate { graph, view } => {
            egraph_core::validate(&read::<Graph>(&graph)?, &read::<View>(&view)?).map_err(core)
        }
        Command::Project { graph, view, cut, out } => {
            let cut = cut.as_deref().map(read::<Cut>).transpose()?.unwrap_or_default();
            let projection =
                egraph_core::project(&read::<Graph>(&graph)?, &read::<View>(&view)?, &cut).map_err(core)?;
            let text = serde_json::to_string_pretty(&projection).map_err(|e| Failure("serialize", e.to_string()))?;
            fs::write(&out, format!("{text}\n")).map_err(|e| Failure("io", format!("{}: {e}", out.display())))
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(code, message)) => {
            eprintln!("{code}: {message}");
            ExitCode::FAILURE
        }
    }
}
