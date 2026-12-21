//! The two documents' shells: every graph and node this crate makes starts from these, so none repeats the empty fields.

use std::collections::BTreeMap;

use egraph_core::model::annotation::{Annotations, Values};
use egraph_core::model::graph::{Edge, Graph, Node, SCHEMA};

/// A graph with nodes and edges and nothing else: no signals, intrinsics or annotations.
#[must_use]
pub fn graph(domain: Option<String>, title: Option<String>, nodes: Vec<Node>, edges: Vec<Edge>) -> Graph {
    Graph {
        schema: SCHEMA.to_owned(),
        domain,
        title,
        nodes,
        edges,
        signals: Vec::new(),
        intrinsics: None,
        namespaces: Vec::new(),
        annotations: Annotations::default(),
        annotation_errors: Vec::new(),
    }
}

/// A node with its four identifying fields and nothing else: no metrics, props, source or traits.
#[must_use]
pub fn node(id: &str, label: &str, name: &str, parent: Option<String>) -> Node {
    Node {
        id: id.to_owned(),
        label: label.to_owned(),
        name: name.to_owned(),
        parent,
        metrics: BTreeMap::default(),
        props: None,
        source: None,
        traits: Values::default(),
    }
}
