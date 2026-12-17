//! `annotation/0.1` and the annotation parts of `graph/0.1`: namespaced, versioned values on the graph and on its nodes.
//! The core stores, validates, merges and rolls them up; it never reads their meaning.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The schema tag of an annotation document.
pub const SCHEMA: &str = "annotation/0.1";

/// What one namespace says about one target: key to value.
pub type Values = BTreeMap<String, Value>;

/// What every namespace says about one target: namespace to its values.
pub type Layers = BTreeMap<String, Values>;

/// How a namespace's key aggregates up the containment: over the node and everything below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Aggregation {
    /// How many nodes carry the key, whatever the value.
    Count,
    /// Sum of numbers.
    Sum,
    /// Smallest number.
    Min,
    /// Largest number.
    Max,
    /// True when any boolean is true.
    Any,
    /// True when every boolean is true.
    All,
    /// The distinct scalars, sorted; an array contributes its members.
    Set,
}

impl Aggregation {
    /// Whether `value` is something this aggregation can take.
    #[must_use]
    pub fn fits(self, value: &Value) -> bool {
        let scalar = |v: &Value| !matches!(v, Value::Array(_) | Value::Object(_));
        match self {
            Self::Count => true,
            Self::Sum | Self::Min | Self::Max => value.is_number(),
            Self::Any | Self::All => value.is_boolean(),
            Self::Set => value
                .as_array()
                .map_or_else(|| scalar(value), |items| items.iter().all(scalar)),
        }
    }
}

/// A namespace declaration: who writes under `name`, at which version, and how its keys roll up.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Namespace {
    pub name: String,
    pub version: String,
    /// `<tool>:<name>@<version>` of whatever produced the values.
    pub provenance: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rollup: BTreeMap<String, Aggregation>,
    /// A JSON Schema for the values; copied, never evaluated by the core.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
}

/// The annotations of a graph: its own, and its nodes'.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Annotations {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub graph: Layers,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, Layers>,
}

impl Annotations {
    /// Nothing to say about the graph nor about any node.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.graph.is_empty() && self.nodes.is_empty()
    }
}

/// How far below a node a lookup reaches: the node alone, or every node under it with the node's roll-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Depth {
    Node,
    Subtree,
}

/// What a lookup answers: the extrinsic layers of the node, or of every annotated node under it, and the node's
/// roll-up over that subtree.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Slice {
    pub node: String,
    /// Node id to its layers: only nodes that carry something.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layers: BTreeMap<String, Layers>,
    /// The node's roll-up of every declared key; absent for a node alone and for elements.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rollup: Layers,
}

/// Why an annotator produced nothing for its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ErrorKind {
    Panic,
    Timeout,
    Error,
    Refused,
}

/// A failed annotator, recorded where the scan finished anyway.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AnnotationError {
    pub namespace: String,
    pub kind: ErrorKind,
    pub message: String,
    /// The node id, or `source:<uri>`, the failure is about; absent when it concerns the graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// One writer's contribution: its namespace, and the values it put under it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema: String,
    pub namespace: Namespace,
    /// Values about the graph itself.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub graph: Values,
    /// Values about nodes, by node id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: BTreeMap<String, Values>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<AnnotationError>,
    /// The digest of the graph it read: merging refuses a different graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}
