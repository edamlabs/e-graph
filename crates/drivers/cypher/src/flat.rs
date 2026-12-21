//! A `graph/0.1` document as flat rows, and back.
//!
//! The engines hold scalars: `metrics`, `props`, `source` and `traits` travel as JSON text in one property each,
//! and `parent` is a property, not an edge, so no algorithm sees containment as a relation.

use egraph_core::model::annotation::Annotations;
use egraph_core::model::graph::{Edge, Graph, Node, SCHEMA};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::Result;

/// A node as the engines store it.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeRow {
    pub id: String,
    pub label: String,
    pub name: String,
    pub parent: Option<String>,
    pub metrics: String,
    pub props: Option<String>,
    pub source: Option<String>,
    pub traits: String,
}

/// An edge as the engines store it.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeRow {
    pub from: String,
    pub to: String,
    pub label: String,
    pub weight: f64,
    pub props: Option<String>,
}

fn encode<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

fn encode_opt(value: Option<&Value>) -> Result<Option<String>> {
    value.map(encode).transpose()
}

fn decode<T: DeserializeOwned>(text: &str) -> Result<T> {
    Ok(serde_json::from_str(text)?)
}

fn decode_opt(text: Option<&str>) -> Result<Option<Value>> {
    text.map(decode).transpose()
}

impl NodeRow {
    /// The row of a node.
    ///
    /// # Errors
    /// A value that JSON cannot write.
    pub fn of(node: &Node) -> Result<Self> {
        Ok(Self {
            id: node.id.clone(),
            label: node.label.clone(),
            name: node.name.clone(),
            parent: node.parent.clone(),
            metrics: encode(&node.metrics)?,
            props: encode_opt(node.props.as_ref())?,
            source: encode_opt(node.source.as_ref())?,
            traits: encode(&node.traits)?,
        })
    }

    /// The node of a row.
    ///
    /// # Errors
    /// A property that is not the JSON it should be.
    pub fn into_node(self) -> Result<Node> {
        Ok(Node {
            id: self.id,
            label: self.label,
            name: self.name,
            parent: self.parent,
            metrics: decode(&self.metrics)?,
            props: decode_opt(self.props.as_deref())?,
            source: decode_opt(self.source.as_deref())?,
            traits: decode(&self.traits)?,
        })
    }
}

impl EdgeRow {
    /// The row of an edge.
    ///
    /// # Errors
    /// A value that JSON cannot write.
    pub fn of(edge: &Edge) -> Result<Self> {
        Ok(Self {
            from: edge.from.clone(),
            to: edge.to.clone(),
            label: edge.label.clone(),
            weight: edge.weight,
            props: encode_opt(edge.props.as_ref())?,
        })
    }

    /// The edge of a row.
    ///
    /// # Errors
    /// A property that is not the JSON it should be.
    pub fn into_edge(self) -> Result<Edge> {
        Ok(Edge {
            from: self.from,
            to: self.to,
            label: self.label,
            weight: self.weight,
            props: decode_opt(self.props.as_deref())?,
        })
    }
}

/// The rows of a graph's nodes and edges; what the engines do not hold (signals, annotations) is not loaded.
///
/// # Errors
/// A value that JSON cannot write.
pub fn rows(graph: &Graph) -> Result<(Vec<NodeRow>, Vec<EdgeRow>)> {
    Ok((
        graph.nodes.iter().map(NodeRow::of).collect::<Result<_>>()?,
        graph.edges.iter().map(EdgeRow::of).collect::<Result<_>>()?,
    ))
}

/// A graph from what an engine read back, nodes by id and edges by endpoints and label so equal graphs compare equal.
///
/// # Errors
/// A property that is not the JSON it should be.
pub fn graph(nodes: Vec<NodeRow>, edges: Vec<EdgeRow>) -> Result<Graph> {
    let mut nodes: Vec<Node> = nodes.into_iter().map(NodeRow::into_node).collect::<Result<_>>()?;
    let mut edges: Vec<Edge> = edges.into_iter().map(EdgeRow::into_edge).collect::<Result<_>>()?;
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    edges.sort_by(|a, b| {
        (&a.from, &a.to, &a.label)
            .cmp(&(&b.from, &b.to, &b.label))
            .then(a.weight.total_cmp(&b.weight))
    });
    Ok(Graph {
        schema: SCHEMA.to_owned(),
        domain: None,
        title: None,
        nodes,
        edges,
        signals: Vec::new(),
        intrinsics: None,
        namespaces: Vec::new(),
        annotations: Annotations::default(),
        annotation_errors: Vec::new(),
    })
}

/// The nodes and edges of a graph in the order a read back gives them, for comparing what was loaded with what returns.
///
/// # Errors
/// A value that JSON cannot write.
pub fn canon(source: &Graph) -> Result<Graph> {
    let (nodes, edges) = rows(source)?;
    graph(nodes, edges)
}
