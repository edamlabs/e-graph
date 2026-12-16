//! `egraph` binary: the only place that reads and writes files around the core.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand};
use egraph_core::model::graph::Graph;
use egraph_core::model::projection::Projection;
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
        /// Print the time of each phase to stderr.
        #[arg(long)]
        timing: bool,
    },
}

/// A failure as printed: stable code, then message.
struct Failure(&'static str, String);

/// Phase durations, printed to stderr under `--timing`.
struct Clock(Instant);

impl Clock {
    fn lap(&mut self, enabled: bool, phase: &str) {
        let now = Instant::now();
        if enabled {
            eprintln!("{phase:<10}{:>9.1} ms", now.duration_since(self.0).as_secs_f64() * 1e3);
        }
        self.0 = now;
    }
}

fn read<T: DeserializeOwned>(path: &Path, clock: &mut Clock, timing: bool) -> Result<T, Failure> {
    let bytes = fs::read(path).map_err(|e| Failure("io", format!("{}: {e}", path.display())))?;
    clock.lap(timing, "read");
    let value = serde_json::from_slice(&bytes).map_err(|e| Failure("parse", format!("{}: {e}", path.display())));
    clock.lap(timing, "parse");
    value
}

/// The projection as pretty JSON and a newline, streamed to `out` (no 100 MB intermediate buffer).
fn write(projection: &Projection, out: &Path) -> Result<(), Failure> {
    let io = |e: &dyn std::fmt::Display| Failure("io", format!("{}: {e}", out.display()));
    let mut file = BufWriter::new(File::create(out).map_err(|e| io(&e))?);
    serde_json::to_writer_pretty(&mut file, projection).map_err(|e| {
        if e.is_io() {
            io(&e)
        } else {
            Failure("serialize", e.to_string())
        }
    })?;
    file.write_all(b"\n").and_then(|()| file.flush()).map_err(|e| io(&e))
}

fn run(command: Command) -> Result<(), Failure> {
    let core = |e: egraph_core::error::Error| Failure(e.code.as_str(), e.message);
    let mut clock = Clock(Instant::now());
    match command {
        Command::Validate { graph, view } => egraph_core::validate(
            &read::<Graph>(&graph, &mut clock, false)?,
            &read::<View>(&view, &mut clock, false)?,
        )
        .map_err(core),
        Command::Project {
            graph,
            view,
            cut,
            out,
            timing,
        } => {
            let cut = cut
                .as_deref()
                .map(|path| read::<Cut>(path, &mut clock, false))
                .transpose()?
                .unwrap_or_default();
            let graph = read::<Graph>(&graph, &mut clock, timing)?;
            let view = read::<View>(&view, &mut clock, false)?;
            let projection = egraph_core::project(&graph, &view, &cut).map_err(core)?;
            clock.lap(timing, "core");
            let written = write(&projection, &out);
            clock.lap(timing, "write");
            written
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
