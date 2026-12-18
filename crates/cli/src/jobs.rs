//! `egraph jobs`: the command line of the job API. Every answer is JSON on stdout, one line.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Subcommand, ValueEnum};
use egraph_core::model::annotation::Depth;
use egraph_core::model::graph::Graph;
use egraph_engine::annotator::Mode;
use egraph_engine::config::{Config, Loaded};
use egraph_jobs::state::{JobId, Spec, Status};
use egraph_jobs::store::Store;
use egraph_jobs::worker::Worker;
use serde::Serialize;

use crate::Failure;

/// How far below its node a job reaches.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Reach {
    Node,
    Subtree,
}

impl From<Reach> for Depth {
    fn from(reach: Reach) -> Self {
        match reach {
            Reach::Node => Self::Node,
            Reach::Subtree => Self::Subtree,
        }
    }
}

/// What a submit narrows its jobs to, and where their content is read from.
#[derive(Debug, Default, Clone)]
pub struct Aim {
    pub node: Option<String>,
    pub depth: Option<Depth>,
    pub root: Option<PathBuf>,
}

/// The job API.
#[derive(Debug, Subcommand)]
pub enum Jobs {
    /// Submit the job annotators of an `annotators.toml` over a graph; prints one status per job, at once.
    Submit {
        #[arg(long)]
        graph: PathBuf,
        #[arg(long)]
        annotators: PathBuf,
        /// Where jobs are kept (`<dir>/jobs`).
        #[arg(long)]
        dir: PathBuf,
        /// Run over this node only, not the whole graph.
        #[arg(long)]
        node: Option<String>,
        /// With `--node`: the node alone, or everything under it.
        #[arg(long, requires = "node", default_value = "node")]
        depth: Reach,
        /// The directory the graph was scanned from: where annotators that ask for content read the files.
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Where a job is: its state, progress and pid.
    Status {
        id: String,
        #[arg(long)]
        dir: PathBuf,
    },
    /// The `annotation/0.1` document of a job that ended, for `egraph annotate --doc`.
    Result {
        id: String,
        #[arg(long)]
        dir: PathBuf,
    },
    /// Stop a job: its worker is signalled by pid, its annotator killed, its state ends `cancelled`.
    Cancel {
        id: String,
        #[arg(long)]
        dir: PathBuf,
    },
    /// Run one job in this process (what `submit` starts, detached; not for people).
    Work {
        id: String,
        #[arg(long)]
        dir: PathBuf,
    },
}

fn say(value: &impl Serialize) -> Result<(), Failure> {
    let line = serde_json::to_string(value).map_err(|e| Failure("serialize", e.to_string()))?;
    writeln!(io::stdout(), "{line}").map_err(|e| Failure("io", e.to_string()))
}

fn job(error: &egraph_jobs::store::Error) -> Failure {
    Failure("job", error.to_string())
}

/// Submit every job-mode annotator of `loaded` over the graph at `graph`, start a worker for each new one, print them.
pub fn submit(dir: &Path, graph: &Path, loaded: &Loaded, aim: &Aim) -> Result<Vec<Status>, Failure> {
    let path = fs::canonicalize(graph).map_err(|e| Failure("io", format!("{}: {e}", graph.display())))?;
    let bytes = fs::read(&path).map_err(|e| Failure("io", format!("{}: {e}", path.display())))?;
    let digest = egraph_core::digest(
        &serde_json::from_slice::<Graph>(&bytes).map_err(|e| Failure("parse", format!("{}: {e}", path.display())))?,
    );
    let store = Store::new(dir);
    let exe = std::env::current_exe().map_err(|e| Failure("io", e.to_string()))?;
    loaded
        .registry
        .entries()
        .iter()
        .map(|entry| entry.annotator.manifest())
        .filter(|manifest| manifest.mode == Mode::Job)
        .map(|manifest| {
            let spec = Spec {
                graph: path.clone(),
                digest: digest.clone(),
                manifest: manifest.clone(),
                launch: loaded.specs.get(&manifest.namespace.name).cloned(),
                node: aim.node.clone(),
                depth: aim.node.as_ref().and(aim.depth),
                root: aim.root.clone(),
            };
            let (status, created) = store.submit(&spec).map_err(|e| job(&e))?;
            if created {
                Worker::spawn(&exe, dir, &store, &status.id).map_err(|e| job(&e))?;
            }
            say(&status)?;
            Ok(status)
        })
        .collect()
}

impl Jobs {
    /// Run the command.
    pub fn run(self) -> Result<(), Failure> {
        match self {
            Self::Submit {
                graph,
                annotators,
                dir,
                node,
                depth,
                root,
            } => {
                let loaded = Config::load(&annotators)
                    .map_err(|e| Failure("annotators", e.to_string()))?
                    .registry();
                let root = root
                    .map(|root| fs::canonicalize(&root).map_err(|e| Failure("io", format!("{}: {e}", root.display()))))
                    .transpose()?;
                let aim = Aim {
                    node,
                    depth: Some(depth.into()),
                    root,
                };
                submit(&dir, &graph, &loaded, &aim).map(drop)
            }
            Self::Status { id, dir } => say(&Store::new(&dir).status(&JobId::named(&id)).map_err(|e| job(&e))?),
            Self::Result { id, dir } => say(&Store::new(&dir).result(&JobId::named(&id)).map_err(|e| job(&e))?),
            Self::Cancel { id, dir } => say(&Store::new(&dir).cancel(&JobId::named(&id)).map_err(|e| job(&e))?),
            Self::Work { id, dir } => Worker::run(&Store::new(&dir), &JobId::named(&id))
                .map(drop)
                .map_err(|e| job(&e)),
        }
    }
}
