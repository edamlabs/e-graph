//! The annotator door: what an annotator declares, what it reads, what it may write, and the registry that refuses
//! two writers of one namespace. The mechanism knows no analysis; annotators exist in the tools that plug in.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use kernel::model::annotation::{AnnotationError, ErrorKind, Layers, Namespace, Values};
use kernel::model::graph::{Edge, Graph, Node};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version this engine speaks; a manifest declaring another is refused, never coerced.
pub const API_VERSION: u32 = 1;

/// How long a direct annotator may take for one call before its result is discarded.
pub const DEADLINE: Duration = Duration::from_secs(30);

/// The target of a patch that is about the graph itself.
pub const GRAPH: &str = "graph";

/// The prefix of a patch target that names a source by its uri; the engine resolves it to the node it came from.
pub const SOURCE: &str = "source:";

/// What an annotator reads: one source beside the parse, one node, one subtree, or the whole graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Source,
    Node,
    Partition,
    Graph,
}

/// Whether the result is in the emitted graph (`direct`) or lands later as a job's document (`job`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Direct,
    Job,
}

/// What literal text an annotator is handed beside its input: none, or the text its node stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Content {
    #[default]
    None,
    Node,
}

impl Content {
    /// Whether nothing is asked: the manifest then says nothing about it.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// Whether a node annotator is also handed what it wrote for each node's children, run from the deepest level up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Cascade {
    #[default]
    None,
    /// Children before parents: each node's input carries `below`, its direct children's values of this namespace.
    Up,
}

impl Cascade {
    /// Whether nothing is asked: the manifest then says nothing about it.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// Everything an annotator declares about itself.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The namespace it writes: one writer each.
    pub namespace: Namespace,
    pub scope: Scope,
    #[serde(default)]
    pub mode: Mode,
    /// Annotators of one stage run together and read only what earlier stages wrote.
    #[serde(default)]
    pub stage: u32,
    /// The namespaces of earlier stages this annotator reads next to the model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<String>,
    /// File extensions it applies to; every source when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    /// The literal text it is handed; a node annotator of a direct scan only, whose node's file was read as its bytes.
    #[serde(default, skip_serializing_if = "Content::is_none")]
    pub content: Content,
    /// Run bottom-up over the containment, each parent handed its children's values; a node annotator only.
    #[serde(default, skip_serializing_if = "Cascade::is_none")]
    pub cascade: Cascade,
    pub api_version: u32,
}

impl Manifest {
    /// Whether a source named `path` is one this annotator wants.
    #[must_use]
    pub fn wants(&self, path: &str) -> bool {
        self.languages.is_empty()
            || path
                .rsplit_once('.')
                .is_some_and(|(_, extension)| self.languages.iter().any(|l| l == extension))
    }
}

/// One value an annotator puts: under its own namespace, at `target`, for `key`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Put {
    /// A node id, [`GRAPH`], or `source:<uri>`.
    pub target: String,
    pub key: String,
    pub value: Value,
}

/// What a call yields: the values it puts.
pub type Patch = Vec<Put>;

/// A call that produced nothing, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: ErrorKind,
    pub message: String,
    pub target: Option<String>,
}

impl Failure {
    fn of(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            target: None,
        }
    }

    /// An annotator that reports its own error.
    #[must_use]
    pub fn error(message: impl Into<String>) -> Self {
        Self::of(ErrorKind::Error, message)
    }

    /// An annotator that took longer than its deadline.
    #[must_use]
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::of(ErrorKind::Timeout, message)
    }

    /// An annotator that panicked.
    #[must_use]
    pub fn panic(message: impl Into<String>) -> Self {
        Self::of(ErrorKind::Panic, message)
    }

    /// The same failure about `target`.
    #[must_use]
    pub fn about(self, target: impl Into<String>) -> Self {
        Self {
            target: Some(target.into()),
            ..self
        }
    }

    /// The record the graph carries for it, under `namespace`.
    #[must_use]
    pub fn record(&self, namespace: &str) -> AnnotationError {
        AnnotationError {
            namespace: namespace.to_owned(),
            kind: self.kind,
            message: self.message.clone(),
            target: self.target.clone(),
        }
    }
}

/// What one call reads. Serialized as the stdio protocol sends it: the scope names the variant, so none is tagged.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Input<'a> {
    /// One source, read as the domain parses it.
    Source { path: &'a str, text: &'a str },
    /// One node of the frozen graph, nearest ancestor first, with the relations it takes part in.
    Node {
        node: &'a Node,
        ancestors: Vec<&'a Node>,
        incoming: Vec<&'a Edge>,
        outgoing: Vec<&'a Edge>,
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        reads: Layers,
        /// The text the node stands for, when the manifest asks for it and the scan still holds it.
        #[serde(skip_serializing_if = "Option::is_none")]
        content: Option<&'a str>,
        /// Under a [`Cascade::Up`] manifest: what this annotator wrote for each direct child, by child id.
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        below: BTreeMap<&'a str, &'a Values>,
    },
    /// A root container and everything below it, with every edge that touches the subtree.
    Partition {
        root: &'a Node,
        nodes: Vec<&'a Node>,
        edges: Vec<&'a Edge>,
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        reads: BTreeMap<&'a str, Layers>,
    },
    /// The whole graph, with what earlier stages wrote.
    Graph { graph: &'a Graph },
}

/// An annotator: declares itself, then answers inputs of its scope. Any language plugs in behind this trait.
pub trait Annotator: Send + Sync {
    /// What it declares; never changes.
    fn manifest(&self) -> &Manifest;

    /// The patch for one input.
    ///
    /// # Errors
    /// Whatever the annotator could not do; the scan records it and goes on.
    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure>;

    /// The patch for a batch: one message for an out-of-process annotator, the inputs in turn for the rest.
    ///
    /// # Errors
    /// The first failure of the batch.
    fn run_batch(&self, inputs: &[Input<'_>]) -> Result<Patch, Failure> {
        inputs.iter().try_fold(Patch::new(), |mut patch, input| {
            patch.extend(self.run(input)?);
            Ok(patch)
        })
    }

    /// Cut short whatever it holds open (a child process); a no-op for an in-process annotator.
    fn stop(&self) {}
}

/// Why an annotator was not accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("namespace `{0}` already has its writer")]
    Writer(String),
    #[error("namespace `{namespace}` speaks api version {found}, this engine speaks {API_VERSION}")]
    Version { namespace: String, found: u32 },
    #[error("namespace `{0}` is a source-scope annotator in job mode: a job reads a finished graph")]
    Source(String),
    #[error("namespace `{0}` cascades outside the node scope: only a node has children to read")]
    Cascade(String),
}

impl Refusal {
    /// The namespace the refusal is about.
    #[must_use]
    pub fn namespace(&self) -> &str {
        match self {
            Self::Writer(namespace)
            | Self::Version { namespace, .. }
            | Self::Source(namespace)
            | Self::Cascade(namespace) => namespace,
        }
    }

    /// The record the graph carries for it.
    #[must_use]
    pub fn record(&self) -> AnnotationError {
        AnnotationError {
            namespace: self.namespace().to_owned(),
            kind: ErrorKind::Refused,
            message: self.to_string(),
            target: None,
        }
    }
}

/// An accepted annotator and the time it has per call.
pub struct Entry {
    pub annotator: Arc<dyn Annotator>,
    pub deadline: Duration,
}

/// The annotators of a run, one writer per namespace, kept in namespace order so no run depends on registration order.
#[derive(Default)]
pub struct Registry {
    entries: Vec<Entry>,
    refused: Vec<AnnotationError>,
}

impl Registry {
    /// An empty registry: a run through it is the plain run.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Accept an annotator with the default deadline.
    ///
    /// # Errors
    /// A second writer of its namespace, a version this engine does not speak, a source annotator in job mode.
    pub fn add(&mut self, annotator: Arc<dyn Annotator>) -> Result<(), Refusal> {
        self.add_within(annotator, DEADLINE)
    }

    /// Accept an annotator that gets `deadline` per call.
    ///
    /// # Errors
    /// As [`Registry::add`].
    pub fn add_within(&mut self, annotator: Arc<dyn Annotator>, deadline: Duration) -> Result<(), Refusal> {
        let manifest = annotator.manifest();
        let name = manifest.namespace.name.clone();
        match (
            manifest.api_version == API_VERSION,
            manifest.mode == Mode::Job && manifest.scope == Scope::Source,
            manifest.cascade == Cascade::Up && manifest.scope != Scope::Node,
            self.entries
                .iter()
                .any(|e| e.annotator.manifest().namespace.name == name),
        ) {
            (false, ..) => Err(Refusal::Version {
                namespace: name,
                found: manifest.api_version,
            }),
            (_, true, ..) => Err(Refusal::Source(name)),
            (_, _, true, _) => Err(Refusal::Cascade(name)),
            (.., true) => Err(Refusal::Writer(name)),
            _ => {
                self.entries.push(Entry { annotator, deadline });
                self.entries.sort_by(|a, b| {
                    a.annotator
                        .manifest()
                        .namespace
                        .name
                        .cmp(&b.annotator.manifest().namespace.name)
                });
                Ok(())
            }
        }
    }

    /// Record an annotator that could not even be loaded; the graph carries it as an error.
    pub fn refuse(&mut self, record: AnnotationError) {
        self.refused.push(record);
    }

    /// The accepted annotators, in namespace order.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The records of annotators that were refused or could not load.
    #[must_use]
    pub fn refused(&self) -> &[AnnotationError] {
        &self.refused
    }

    /// Nothing registered, nothing refused.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.refused.is_empty()
    }

    /// Cut short every annotator's open resources.
    pub fn stop(&self) {
        self.entries.iter().for_each(|e| e.annotator.stop());
    }
}

#[cfg(test)]
mod tests;
