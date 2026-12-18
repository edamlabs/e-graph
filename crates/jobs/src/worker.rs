//! The worker: the process `egraph jobs work <id>` is. It runs one job from the store and ends it there.
//!
//! A `TERM` is a cancel: the annotator's child process is killed, the job ends `cancelled`, nothing is left running.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use egraph_core::model::graph::Graph;
use egraph_engine::annotator::Annotator;
use egraph_engine::stdio::StdioAnnotator;
use tokio::signal::unix::{SignalKind, signal};

use crate::exec::Exec;
use crate::fetch::Fetch;
use crate::state::{JobId, Spec, State, Status, Work};
use crate::store::{Error, Store};

/// A job that gives its annotator no timeout may keep it silent this long: seven days.
const SILENCE_MS: u64 = 604_800_000;

/// Progress is written when it moved by at least this much.
const STEP: f64 = 0.02;

/// Starts and is the process that runs a job.
pub struct Worker;

impl Worker {
    /// Start `exe jobs work <id> --dir <dir>` detached from this process (its own process group), and record its pid.
    ///
    /// # Errors
    /// The worker cannot be started.
    pub fn spawn(exe: &Path, dir: &Path, store: &Store, id: &JobId) -> Result<u32, Error> {
        let mut child = Command::new(exe)
            .args(["jobs", "work", id.as_str(), "--dir"])
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| Error::Launch(format!("{}: {e}", exe.display())))?;
        let pid = child.id();
        store.note(id, pid)?;
        // ### A door outlives its workers: waiting for each is what keeps an ended one from staying a zombie.
        std::thread::spawn(move || child.wait());
        Ok(pid)
    }

    fn run_end(store: &Store, status: Status, state: State, message: Option<String>) -> Result<State, Error> {
        store.write(&status.ended(state, message))?;
        Ok(state)
    }

    /// The graph a job reads, as it was when the job was submitted.
    fn run_graph(spec: &Spec) -> Result<Graph, Error> {
        let bytes = fs::read(&spec.graph).map_err(|e| Error::Io(spec.graph.clone(), e))?;
        let graph: Graph = serde_json::from_slice(&bytes).map_err(|e| Error::Json(spec.graph.clone(), e))?;
        (egraph_core::digest(&graph) == spec.digest)
            .then_some(graph)
            .ok_or_else(|| Error::Engine("the graph changed since the job was submitted".to_owned()))
    }

    async fn run_work(store: &Store, id: &JobId) -> Result<State, Error> {
        let spec = store.spec(id)?;
        let pid = std::process::id();
        store.note(id, pid)?;
        let status = store.status(id)?.running(Some(pid));
        store.write(&status)?;
        match spec.work {
            Work::Annotate => Self::run_annotate(store, id, spec, status).await,
            Work::Fetch => Self::run_fetch(store, id, spec, status).await,
        }
    }

    async fn run_fetch(store: &Store, id: &JobId, spec: Spec, status: Status) -> Result<State, Error> {
        let fail = |message: String| Self::run_end(store, status.clone(), State::Failed, Some(message));
        let graph = match Self::run_graph(&spec) {
            Ok(graph) => graph,
            Err(error) => return fail(error.to_string()),
        };
        let mut task = tokio::task::spawn_blocking(move || Fetch::run(&graph, &spec));
        let mut term = signal(SignalKind::terminate()).map_err(|e| Error::Launch(e.to_string()))?;
        tokio::select! {
            _ = term.recv() => Self::run_end(store, status, State::Cancelled, None),
            done = &mut task => match done.map_err(|e| Error::Engine(e.to_string())).and_then(|run| run) {
                Err(error) => fail(error.to_string()),
                Ok(content) => {
                    store.keep_content(id, &content)?;
                    Self::run_end(store, status, State::Done, None)
                }
            },
        }
    }

    async fn run_annotate(store: &Store, id: &JobId, spec: Spec, status: Status) -> Result<State, Error> {
        let fail = |message: String| Self::run_end(store, status.clone(), State::Failed, Some(message));
        let Some(mut launch) = spec.launch.clone() else {
            return fail("the job has no annotator to start".to_owned());
        };
        launch.timeout_ms.get_or_insert(SILENCE_MS);
        let annotator = match StdioAnnotator::spawn(&launch) {
            Ok(annotator) => Arc::new(annotator),
            Err(failure) => return fail(failure.message),
        };
        let stop: Arc<dyn Annotator> = annotator.clone();
        let graph = match Self::run_graph(&spec) {
            Ok(graph) => graph,
            Err(error) => return fail(error.to_string()),
        };
        if annotator.manifest() != &spec.manifest {
            return fail("the annotator's manifest changed since the job was submitted".to_owned());
        }
        let last = Mutex::new(0.0_f64);
        let running = status.clone();
        let writer = store.clone();
        let mut task = tokio::task::spawn_blocking(move || {
            Exec::run(&graph, annotator, &spec, &|fraction| {
                let mut seen = last.lock().unwrap_or_else(PoisonError::into_inner);
                if fraction - *seen >= STEP {
                    *seen = fraction;
                    let _ = writer.write(&Status {
                        progress: fraction,
                        ..running.clone()
                    });
                }
            })
        });
        let mut term = signal(SignalKind::terminate()).map_err(|e| Error::Launch(e.to_string()))?;
        tokio::select! {
            _ = term.recv() => {
                stop.stop();
                let _ = task.await;
                Self::run_end(store, status, State::Cancelled, None)
            }
            done = &mut task => match done.map_err(|e| Error::Engine(e.to_string())).and_then(|run| run) {
                Err(error) => fail(error.to_string()),
                Ok(outcome) => {
                    store.keep(id, &outcome.document)?;
                    match outcome.failure {
                        None => Self::run_end(store, status, State::Done, None),
                        Some(message) => Self::run_end(store, status, State::Failed, Some(message)),
                    }
                }
            },
        }
    }

    /// Run the job `id` of `store` to its end, in this process.
    ///
    /// # Errors
    /// The store cannot be read or written; a failure of the annotator is the job's state, not an error here.
    pub fn run(store: &Store, id: &JobId) -> Result<State, Error> {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|e| Error::Launch(e.to_string()))?
            .block_on(Self::run_work(store, id))
    }
}
