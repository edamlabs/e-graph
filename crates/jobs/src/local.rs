//! Jobs in the caller's own process, for Rust callers: submit an annotator over a graph, poll, fetch, cancel.
//! The state lands in the same store a worker process writes, so any other process can poll it too.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use egraph_core::model::annotation::Document;
use egraph_core::model::graph::Graph;
use egraph_engine::annotator::Annotator;
use egraph_engine::tuning::Tuning;
use tokio::sync::Semaphore;

use crate::exec::Exec;
use crate::state::{Aim, JobId, Spec, State, Status};
use crate::store::{Error, Store};

/// What a running job lets its canceller reach.
struct Live {
    annotator: Arc<dyn Annotator>,
    cancelled: Arc<AtomicBool>,
}

/// Asynchronous annotator jobs, at most `concurrency` running at once.
pub struct Jobs {
    store: Store,
    permits: Arc<Semaphore>,
    live: Arc<Mutex<HashMap<JobId, Live>>>,
}

impl Jobs {
    /// Jobs stored under `dir`, `concurrency` at a time.
    #[must_use]
    pub fn new(dir: &Path, concurrency: usize) -> Self {
        Self {
            store: Store::new(dir),
            permits: Arc::new(Semaphore::new(concurrency.max(1))),
            live: Arc::default(),
        }
    }

    /// Submit `annotator` over `graph`: the id comes back at once, the work goes on behind it. The same annotator
    /// over the same graph is the same job.
    ///
    /// # Errors
    /// The store cannot be written.
    pub async fn submit(&self, graph: Graph, annotator: Arc<dyn Annotator>) -> Result<Status, Error> {
        self.submit_over(graph, annotator, Aim::default()).await
    }

    /// [`Jobs::submit`] over the part of the graph `aim` names: a node, or a node and what is under it, with the root its
    /// files are read from. A different aim is a different job.
    ///
    /// # Errors
    /// The store cannot be written.
    pub async fn submit_over(&self, graph: Graph, annotator: Arc<dyn Annotator>, aim: Aim) -> Result<Status, Error> {
        let digest_graph = graph.clone();
        let digest = tokio::task::spawn_blocking(move || egraph_core::digest(&digest_graph))
            .await
            .map_err(|e| Error::Engine(e.to_string()))?;
        let spec = Spec::annotate(
            PathBuf::new(),
            digest,
            annotator.manifest().clone(),
            None,
            aim,
            Tuning::default(),
        );
        let (status, created) = self.store.submit(&spec)?;
        if !created {
            return Ok(status);
        }
        let (id, again) = (status.id.clone(), status.id.clone());
        let cancelled = Arc::new(AtomicBool::new(false));
        self.live.lock().unwrap_or_else(PoisonError::into_inner).insert(
            id.clone(),
            Live {
                annotator: Arc::clone(&annotator),
                cancelled: Arc::clone(&cancelled),
            },
        );
        let job = spec.clone();
        let (store, permits, live) = (self.store.clone(), Arc::clone(&self.permits), Arc::clone(&self.live));
        tokio::spawn(async move {
            let permit = permits.acquire_owned().await;
            let running = status.clone().running(None);
            let started = !cancelled.load(Ordering::SeqCst) && store.write(&running).is_ok();
            let outcome = if started {
                let (progress, base) = (store.clone(), running.clone());
                tokio::task::spawn_blocking(move || {
                    Exec::run(&graph, annotator, &job, &|fraction| {
                        let _ = progress.write(&Status {
                            progress: fraction,
                            ..base.clone()
                        });
                    })
                })
                .await
                .map_err(|e| Error::Engine(e.to_string()))
                .and_then(|run| run)
                .map(Some)
            } else {
                Ok(None)
            };
            drop(permit);
            live.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
            let ended = match (outcome, cancelled.load(Ordering::SeqCst)) {
                (_, true) | (Ok(None), _) => return,
                (Err(error), false) => running.ended(State::Failed, Some(error.to_string())),
                (Ok(Some(outcome)), false) => match store.keep(&id, &outcome.document) {
                    Err(error) => running.ended(State::Failed, Some(error.to_string())),
                    Ok(()) => match outcome.failure {
                        None => running.ended(State::Done, None),
                        Some(message) => running.ended(State::Failed, Some(message)),
                    },
                },
            };
            let _ = store.write(&ended);
        });
        self.store.status(&again)
    }

    /// Where the job is.
    ///
    /// # Errors
    /// An id that names no job.
    pub fn status(&self, id: &JobId) -> Result<Status, Error> {
        self.store.status(id)
    }

    /// The `annotation/0.1` document of a job that ended.
    ///
    /// # Errors
    /// An id that names no job, or a job that has not ended.
    pub fn result(&self, id: &JobId) -> Result<Document, Error> {
        self.store.result(id)
    }

    /// Stop a job: its annotator is told to stop, whatever it still produces is dropped, the state ends `cancelled`.
    ///
    /// # Errors
    /// An id that names no job.
    pub fn cancel(&self, id: &JobId) -> Result<Status, Error> {
        let live = self.live.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        if let Some(live) = live {
            live.cancelled.store(true, Ordering::SeqCst);
            live.annotator.stop();
        }
        self.store.cancel(id)
    }
}
