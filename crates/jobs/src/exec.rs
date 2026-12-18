//! One job's run: the annotator over a finished graph, through the engine's own scheduler, into one document.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use egraph_content::content::Content as Resolved;
use egraph_content::file::FilePort;
use egraph_content::locator::Locator;
use egraph_content::resolver::Resolver;
use egraph_core::model::annotation::{AnnotationError, Depth, Document, ErrorKind};
use egraph_core::model::graph::Graph;
use egraph_engine::annotator::{Annotator, Content, Registry, SOURCE};
use egraph_engine::schedule::{Schedule, Texts};

use crate::slice::Slice;
use crate::state::Spec;
use crate::store::Error;

/// What a run leaves: the document, and why the annotator failed when it did.
pub struct Outcome {
    pub document: Document,
    pub failure: Option<String>,
}

/// Runs the annotator of a job.
pub struct Exec;

impl Exec {
    /// The files the nodes of `graph` locate, resolved whole under `root`: the texts that were read, and a record for
    /// each file that could not be (changed since the scan, or gone).
    fn run_texts(
        graph: &Graph,
        slice: &Graph,
        root: &std::path::Path,
        name: &str,
    ) -> Result<(Texts, Vec<AnnotationError>), Error> {
        let port = FilePort::rooted(root).map_err(|e| Error::Io(root.to_owned(), e))?;
        let uris: BTreeSet<String> = slice
            .nodes
            .iter()
            .filter_map(|node| Some(Locator::of(node.source.as_ref()?)?.uri))
            .collect();
        let wanted: Vec<&str> = uris.iter().map(String::as_str).collect();
        let resolved = Resolver::new().with("file", port).resolve_files(graph, &wanted);
        let texts = resolved
            .iter()
            .filter_map(|(uri, content)| match content {
                Resolved::Text(text) => Some((uri.clone(), text.text.clone())),
                Resolved::Refused(_) => None,
            })
            .collect();
        let refusals = resolved
            .iter()
            .filter_map(|(uri, content)| match content {
                Resolved::Refused(refusal) => Some(AnnotationError {
                    namespace: name.to_owned(),
                    kind: ErrorKind::Refused,
                    message: format!(
                        "`{uri}` is {} since the graph was read: its nodes have no content",
                        format!("{:?}", refusal.state).to_lowercase()
                    ),
                    target: Some(format!("{SOURCE}{uri}")),
                }),
                Resolved::Text(_) => None,
            })
            .collect();
        Ok((texts, refusals))
    }

    /// The `annotation/0.1` document of `annotator` over `graph`, the graph of `spec` (or the slice of it `spec` names),
    /// stamped with the digest of the graph it read.
    ///
    /// A manifest asking for content gets each node's text read from `spec.root`; a file that changed since the scan,
    /// or is gone, gives its nodes none and is recorded `refused`, as is a job with no root to read from.
    ///
    /// # Errors
    /// The annotator is refused by a registry, a node the graph does not hold, a root that cannot be read, or the
    /// core refuses its document: a bug of the engine.
    pub fn run(
        graph: &Graph,
        annotator: Arc<dyn Annotator>,
        spec: &Spec,
        progress: &(dyn Fn(f64) + Sync),
    ) -> Result<Outcome, Error> {
        let manifest = annotator.manifest().clone();
        let (mode, name) = (manifest.mode, manifest.namespace.name.clone());
        let slice = spec
            .node
            .as_deref()
            .map(|node| Slice::cut(graph, node, spec.depth.unwrap_or(Depth::Node)))
            .transpose()?;
        let asks = manifest.content == Content::Node;
        let (texts, mut refusals) = match (asks, spec.root.as_deref()) {
            (true, Some(root)) => Self::run_texts(graph, slice.as_ref().unwrap_or(graph), root, &name)?,
            (true, None) => (
                Texts::new(),
                vec![AnnotationError {
                    namespace: name,
                    kind: ErrorKind::Refused,
                    message: "the job asks for content but names no root to read the files from".to_owned(),
                    target: None,
                }],
            ),
            (false, _) => (Texts::new(), Vec::new()),
        };
        let mut registry = Registry::new();
        registry
            .add_within(annotator, Duration::MAX)
            .map_err(|refusal| Error::Engine(refusal.to_string()))?;
        let mut annotated = Schedule::new(&registry, mode)
            .tuned(spec.tuning)
            .reading(&texts)
            .run(slice.unwrap_or_else(|| graph.clone()), Vec::new(), progress)
            .map_err(|e| Error::Engine(format!("{}: {}", e.path.display(), e.source)))?;
        let mut document = annotated
            .documents
            .pop()
            .map(|document| Document {
                digest: Some(spec.digest.clone()),
                ..document
            })
            .ok_or_else(|| Error::Engine("the annotator produced no document".to_owned()))?;
        document.errors.append(&mut refusals);
        document.errors.sort();
        document.errors.dedup();
        let failure = document
            .errors
            .iter()
            .find(|e| e.kind != ErrorKind::Refused)
            .map(|e| e.message.clone());
        Ok(Outcome { document, failure })
    }
}
