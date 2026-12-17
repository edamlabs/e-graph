//! One job's run: the annotator over a finished graph, through the engine's own scheduler, into one document.

use std::sync::Arc;
use std::time::Duration;

use egraph_core::model::annotation::{Document, ErrorKind};
use egraph_core::model::graph::Graph;
use egraph_engine::annotator::{Annotator, Registry};
use egraph_engine::schedule::Schedule;

use crate::store::Error;

/// What a run leaves: the document, and why the annotator failed when it did.
pub struct Outcome {
    pub document: Document,
    pub failure: Option<String>,
}

/// Runs the annotator of a job.
pub struct Exec;

impl Exec {
    /// The `annotation/0.1` document of `annotator` over `graph`, stamped with the digest of the graph it read.
    ///
    /// # Errors
    /// The annotator is refused by a registry, or the core refuses its document: a bug of the engine.
    pub fn run(
        graph: Graph,
        annotator: Arc<dyn Annotator>,
        digest: &str,
        progress: &(dyn Fn(f64) + Sync),
    ) -> Result<Outcome, Error> {
        let mode = annotator.manifest().mode;
        let mut registry = Registry::new();
        registry
            .add_within(annotator, Duration::MAX)
            .map_err(|refusal| Error::Engine(refusal.to_string()))?;
        let mut annotated = Schedule::new(&registry, mode)
            .run(graph, Vec::new(), progress)
            .map_err(|e| Error::Engine(format!("{}: {}", e.path.display(), e.source)))?;
        let document = annotated
            .documents
            .pop()
            .map(|document| Document {
                digest: Some(digest.to_owned()),
                ..document
            })
            .ok_or_else(|| Error::Engine("the annotator produced no document".to_owned()))?;
        let failure = document
            .errors
            .iter()
            .find(|e| e.kind != ErrorKind::Refused)
            .map(|e| e.message.clone());
        Ok(Outcome { document, failure })
    }
}
