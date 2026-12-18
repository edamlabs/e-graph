//! What the door needs to run work on demand: the annotators it was given, where its jobs are kept and the graph they
//! read.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use egraph_engine::annotator::{Annotator, Scope};
use egraph_engine::config::Loaded;
use egraph_engine::tuning::Tuning;
use egraph_jobs::state::{Aim, Spec, Status};
use egraph_jobs::store::Store;
use egraph_jobs::worker::Worker;
use serde::Serialize;
use serde_json::json;

use crate::Failure;
use crate::serve::refusal::Refusal;

const JSON: &str = "application/json";
const GRAPHS: &str = "graphs";

/// Where the jobs of a door are kept, and the graph file their workers read.
struct Queue {
    dir: PathBuf,
    store: Store,
    graph: PathBuf,
}

/// The annotators of a door, its jobs, the root its content is read from and how its runs are spread.
pub struct Work {
    loaded: Option<Loaded>,
    queue: Option<Queue>,
    root: Option<PathBuf>,
    digest: String,
}

impl Work {
    /// The work a door can do. A worker is another process, so it reads the graph from a file: `source` when the door
    /// serves it as it is, a copy named by its hash under `<jobs>/graphs` when documents were merged into it first.
    ///
    /// # Errors
    /// A file or directory of the jobs that cannot be written.
    pub fn open(
        loaded: Option<Loaded>,
        jobs: Option<PathBuf>,
        root: Option<PathBuf>,
        graph: &egraph_core::model::graph::Graph,
        source: &Path,
        merged: bool,
    ) -> Result<Self, Failure> {
        let io = |path: &Path, e: std::io::Error| Failure("io", format!("{}: {e}", path.display()));
        let queue = jobs
            .map(|dir| {
                fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
                let file = if merged {
                    let bytes = serde_json::to_vec(graph).map_err(|e| Failure("serialize", e.to_string()))?;
                    let copy = dir
                        .join(GRAPHS)
                        .join(format!("{}.json", egraph_core::hash::sha256(&bytes)));
                    fs::create_dir_all(dir.join(GRAPHS))
                        .and_then(|()| (!copy.exists()).then(|| fs::write(&copy, &bytes)).transpose().map(drop))
                        .map_err(|e| io(&copy, e))?;
                    copy
                } else {
                    fs::canonicalize(source).map_err(|e| io(source, e))?
                };
                let dir = fs::canonicalize(&dir).map_err(|e| io(&dir, e))?;
                Ok::<_, Failure>(Queue {
                    store: Store::new(&dir),
                    dir,
                    graph: file,
                })
            })
            .transpose()?;
        Ok(Self {
            digest: egraph_core::digest(graph),
            loaded,
            queue,
            root,
        })
    }

    /// What the door offers to run: each annotator's namespace, scope, cascade and content, and whether it keeps jobs.
    /// Source-scope annotators read files beside the parse and have nothing to read here, so they are not offered.
    pub fn offered(&self) -> serde_json::Value {
        let annotators: Vec<_> = self
            .loaded
            .iter()
            .flat_map(|loaded| loaded.registry.entries())
            .map(|entry| entry.annotator.manifest())
            .filter(|manifest| manifest.scope != Scope::Source)
            .map(|manifest| {
                json!({
                    "name": manifest.namespace.name,
                    "scope": manifest.scope,
                    "cascade": manifest.cascade,
                    "content": manifest.content,
                })
            })
            .collect();
        json!({ "annotators": annotators, "jobs": self.queue.is_some() })
    }

    /// How a run of this door is spread.
    pub fn tuning(&self) -> Tuning {
        self.loaded.as_ref().map_or_default(|loaded| loaded.tuning)
    }

    /// Whether a load of `nodes` is one the door runs inline.
    ///
    /// # Errors
    /// More nodes than the tuning's `inline_limit`.
    pub fn admit(&self, nodes: usize) -> Result<(), Refusal> {
        let limit = self.tuning().inline_limit;
        (nodes <= limit).then_some(()).ok_or(Refusal::TooLarge { nodes, limit })
    }

    /// The annotator that writes `namespace`, and the job that runs it over `aim`.
    ///
    /// # Errors
    /// No annotators, no such namespace, or an annotator that reads sources beside the parse.
    pub fn annotate(&self, namespace: &str, aim: Aim) -> Result<(Arc<dyn Annotator>, Spec), Refusal> {
        let loaded = self.loaded.as_ref().ok_or(Refusal::NoAnnotators)?;
        let annotator = loaded
            .registry
            .entries()
            .iter()
            .map(|entry| &entry.annotator)
            .find(|annotator| annotator.manifest().namespace.name == namespace)
            .ok_or_else(|| Refusal::UnknownAnnotator(namespace.to_owned()))?;
        let manifest = annotator.manifest().clone();
        (manifest.scope != Scope::Source)
            .then_some(())
            .ok_or_else(|| Refusal::SourceScope(namespace.to_owned()))?;
        let spec = Spec::annotate(
            self.graph(),
            self.digest.clone(),
            manifest,
            loaded.specs.get(namespace).cloned(),
            Aim {
                root: self.root.clone(),
                ..aim
            },
            self.tuning(),
        );
        Ok((Arc::clone(annotator), spec))
    }

    /// The job that reads the content of what `aim` names.
    pub fn fetch(&self, aim: Aim) -> Spec {
        Spec::fetch(
            self.graph(),
            self.digest.clone(),
            Aim {
                root: self.root.clone(),
                ..aim
            },
            self.tuning(),
        )
    }

    fn graph(&self) -> PathBuf {
        self.queue.as_ref().map_or_default(|queue| queue.graph.clone())
    }

    /// The store the jobs of this door are in.
    ///
    /// # Errors
    /// The door was started without `--jobs`.
    pub fn store(&self) -> Result<&Store, Refusal> {
        self.queue.as_ref().map(|queue| &queue.store).ok_or(Refusal::NoJobs)
    }

    /// Accept `spec`: its worker starts behind the answer; the same job twice is one.
    ///
    /// # Errors
    /// No jobs directory, a store that cannot be written, a worker that cannot start.
    pub fn submit(&self, spec: &Spec) -> Result<Response, Refusal> {
        let queue = self.queue.as_ref().ok_or(Refusal::NoJobs)?;
        let (status, created) = queue.store.submit(spec).map_err(Refusal::Job)?;
        if created {
            let exe = std::env::current_exe().map_err(|e| Refusal::Internal(e.to_string()))?;
            Worker::spawn(&exe, &queue.dir, &queue.store, &status.id).map_err(Refusal::Job)?;
        }
        Ok(accepted(&status))
    }
}

/// `202`, and the job: its id and where it is.
fn accepted(status: &Status) -> Response {
    (
        StatusCode::ACCEPTED,
        axum::Json(json!({ "job": status.id, "status": status })),
    )
        .into_response()
}

/// A document as the door answers it, pretty as the store keeps it: an inline run and a job's result are one text.
pub fn document(value: &impl Serialize) -> Result<Response, Refusal> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| Refusal::Internal(e.to_string()))?;
    bytes.push(b'\n');
    Ok(([(CONTENT_TYPE, JSON)], bytes).into_response())
}
