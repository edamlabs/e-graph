//! `graph/0.1`: labelled nodes, a containment forest through `parent`, labelled weighted edges, signals.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::annotation::{AnnotationError, Annotations, Namespace, Values};

/// The schema tag this core reads.
pub const SCHEMA: &str = "graph/0.1";

/// A property graph that knows nothing about how it will be drawn.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub signals: Vec<Signal>,
    /// What the domain declares about the traits it gives its nodes: its name, version and roll-ups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intrinsics: Option<Namespace>,
    /// The annotation namespaces declared here, one writer each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<Namespace>,
    #[serde(default, skip_serializing_if = "Annotations::is_empty")]
    pub annotations: Annotations,
    #[serde(default, rename = "annotationErrors", skip_serializing_if = "Vec::is_empty")]
    pub annotation_errors: Vec<AnnotationError>,
}

/// A node: its label decides its role through the view.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub metrics: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// What the domain knows of the node by parsing it, under the graph's `intrinsics`.
    #[serde(default, skip_serializing_if = "Values::is_empty")]
    pub traits: Values,
}

impl Node {
    /// The named metric, 0 when the node lacks it or the view names none.
    #[must_use]
    pub fn metric(&self, name: Option<&str>) -> f64 {
        name.and_then(|key| self.metrics.get(key)).copied().unwrap_or(0.0)
    }
}

/// A relation: `from` leans on `to` when its label orders.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub label: String,
    #[serde(default = "Edge::unit")]
    pub weight: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<Value>,
}

impl Edge {
    const fn unit() -> f64 {
        1.0
    }
}

/// Gravity of a signal, ordered from mild to severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// Something worth attention about nodes or edges.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    pub id: String,
    pub kind: String,
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default)]
    pub nodes: Vec<String>,
    #[serde(default)]
    pub edges: Vec<[String; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<Value>,
}

#[cfg(test)]
mod tests;
