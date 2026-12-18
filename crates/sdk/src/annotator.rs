//! The four scopes as traits: what each reads, typed, and what each answers. An annotator implements [`Declare`] once
//! and the one scope trait it serves; the compiler refuses a missing or mistyped `run`.

use std::collections::BTreeMap;
use std::future::Future;

use egraph_core::model::annotation::{Layers, Values as Written};
use egraph_core::model::graph::{Edge, Graph, Node};
use egraph_engine::annotator::{Cascade, Content, Failure, Mode};

use crate::values::Values;

/// Who writes a namespace: its name, its version, and the `<tool>:<name>@<version>` that produced the values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub version: String,
    pub provenance: String,
}

impl Identity {
    #[must_use]
    pub fn new(name: impl Into<String>, version: impl Into<String>, provenance: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
            provenance: provenance.into(),
        }
    }
}

/// What every annotator declares, whatever its scope. Everything but the identity has the engine's default.
pub trait Declare: Send + Sync + 'static {
    /// The values it writes for one target.
    type Values: Values;

    /// The namespace it writes, one writer each.
    fn identity(&self) -> Identity;

    /// In the scan (`Direct`) or as a job.
    fn mode(&self) -> Mode {
        Mode::Direct
    }

    /// Annotators of one stage run together and read only what earlier stages wrote.
    fn stage(&self) -> u32 {
        0
    }

    /// The namespaces of earlier stages it reads.
    fn reads(&self) -> Vec<String> {
        Vec::new()
    }

    /// File extensions it applies to; every source when empty.
    fn languages(&self) -> Vec<String> {
        Vec::new()
    }

    /// The literal text it is handed: [`Content::Node`] puts the node's own text in [`NodeView::content`].
    fn content(&self) -> Content {
        Content::None
    }

    /// [`Cascade::Up`] runs a node annotator children first and puts what it wrote for them in [`NodeView::below`].
    fn cascade(&self) -> Cascade {
        Cascade::None
    }
}

/// One source, as the domain parsed it.
#[derive(Debug, Clone, Copy)]
pub struct SourceView<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

/// One node of the frozen graph: its ancestors nearest first, the edges it takes part in, what earlier stages wrote.
#[derive(Debug, Clone, Copy)]
pub struct NodeView<'a> {
    pub node: &'a Node,
    pub ancestors: &'a [&'a Node],
    pub incoming: &'a [&'a Edge],
    pub outgoing: &'a [&'a Edge],
    pub reads: &'a Layers,
    /// The text the node stands for, when [`Declare::content`] asks and the scan still holds it.
    pub content: Option<&'a str>,
    /// Under [`Declare::cascade`] `Up`: what this annotator wrote for each direct child, by child id, as the raw
    /// key-value record (the SDK does not decode it back into [`Declare::Values`]). Empty otherwise.
    pub below: &'a BTreeMap<&'a str, &'a Written>,
}

/// A root container, everything below it, every edge touching it, and what earlier stages wrote per node.
#[derive(Debug, Clone, Copy)]
pub struct PartitionView<'a> {
    pub root: &'a Node,
    pub nodes: &'a [&'a Node],
    pub edges: &'a [&'a Edge],
    pub reads: &'a BTreeMap<&'a str, Layers>,
}

/// Values per target: a node id, `"graph"`, or `source:<uri>`.
pub type Targets<V> = BTreeMap<String, V>;

/// Reads one source beside the parse; writes the node it becomes.
pub trait SourceAnnotator: Declare {
    /// The values for this source, or nothing.
    fn run(&self, source: SourceView<'_>) -> impl Future<Output = Result<Option<Self::Values>, Failure>> + Send;
}

/// Reads one node; writes that node.
pub trait NodeAnnotator: Declare {
    /// The values for this node, or nothing.
    fn run(&self, view: NodeView<'_>) -> impl Future<Output = Result<Option<Self::Values>, Failure>> + Send;
}

/// Reads a subtree; writes any target in it.
pub trait PartitionAnnotator: Declare {
    /// The values per target.
    fn run(&self, view: PartitionView<'_>) -> impl Future<Output = Result<Targets<Self::Values>, Failure>> + Send;
}

/// Reads the whole graph; writes any target, the graph included.
pub trait GraphAnnotator: Declare {
    /// The values per target.
    fn run(&self, graph: &Graph) -> impl Future<Output = Result<Targets<Self::Values>, Failure>> + Send;
}
