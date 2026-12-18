//! What a graph becomes in a typed store: its nodes grouped by label, its edges by type and the labels at their ends.
//!
//! The names come from [`egraph_naming`]: `PascalCase` labels, `UPPER_SNAKE` types, one rule, injective or
//! refused. Every identifier a statement carries is one of these, escaped in backticks; the document's own labels stay
//! as the `label` property, so a read back returns the graph unchanged. `id` is the identity key of every label.

use std::collections::{BTreeMap, HashMap};

use egraph_core::model::graph::Graph;
use egraph_naming::{Ident, Kind, Mode, Names, Scope};

use crate::bank::typed::{MARKER, Slot, bind};
use crate::error::{Error, Result};
use crate::flat::{self, EdgeRow, NodeRow};

/// How a driver writes a graph: flat, or typed under an optional label prefix.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mapping {
    pub mode: Mode,
    /// A word before every label and type (`code` makes `CodeModule` and `CODE_IMPORTS`).
    pub prefix: Option<String>,
    /// What a typed ingest owns in the store: it replaces what this scope wrote and nothing else. Typed needs it.
    pub scope: Option<Scope>,
}

/// The nodes of one label.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeGroup {
    pub label: Ident,
    pub rows: Vec<NodeRow>,
}

/// The edges of one type between the nodes of two labels.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeGroup {
    pub kind: Ident,
    pub from: Ident,
    pub to: Ident,
    pub rows: Vec<EdgeRow>,
}

/// A graph cut for a typed store, in a stable order.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub nodes: Vec<NodeGroup>,
    pub edges: Vec<EdgeGroup>,
}

impl Mapping {
    /// The mapping of a mode, no prefix.
    #[must_use]
    pub const fn new(mode: Mode) -> Self {
        Self {
            mode,
            prefix: None,
            scope: None,
        }
    }

    /// The name of a node label under this mapping.
    ///
    /// # Errors
    /// The label or the prefix has no name.
    pub fn node(&self, label: &str) -> Result<Ident> {
        Ok(Ident::of(Kind::Node, label, self.prefix.as_deref())?)
    }

    /// The name of an edge label under this mapping.
    ///
    /// # Errors
    /// The label or the prefix has no name.
    pub fn edge(&self, label: &str) -> Result<Ident> {
        Ok(Ident::of(Kind::Edge, label, self.prefix.as_deref())?)
    }

    /// The scope a typed ingest writes under.
    ///
    /// # Errors
    /// The mapping has none.
    pub fn scope(&self) -> Result<&Scope> {
        self.scope.as_ref().ok_or(Error::NoScope)
    }

    /// The statement `template` lists the ids joined by an edge of a type between nodes of two labels with, its slots
    /// bound.
    ///
    /// # Errors
    /// The mapping is flat, or a label has no name.
    pub fn linked(&self, template: &str, from: &str, kind: &str, to: &str) -> Result<String> {
        (self.mode == Mode::Typed).then_some(()).ok_or(Error::Flat)?;
        Ok(bind(
            template,
            &[
                (Slot::From, &self.node(from)?),
                (Slot::Type, &self.edge(kind)?),
                (Slot::To, &self.node(to)?),
            ],
        ))
    }

    /// The names a typed store gives the graph's labels and types, checked: injective, and none the marker's.
    ///
    /// # Errors
    /// The mapping is flat, a label has no name or two labels share one, or a label is named as the marker.
    pub fn names(&self, graph: &Graph) -> Result<Names> {
        (self.mode == Mode::Typed).then_some(()).ok_or(Error::Flat)?;
        let names = Names::of(graph, self.prefix.as_deref())?;
        // ### The marker label (a node table on Ladybug) is ours: a document label with its name would be mistaken for it.
        graph
            .nodes
            .iter()
            .filter_map(|node| names.node(&node.label))
            .find(|ident| ident.as_str() == MARKER)
            .map_or(Ok(()), |_| Err(Error::Reserved(MARKER.to_owned())))?;
        Ok(names)
    }

    /// The graph cut by label and type.
    ///
    /// # Errors
    /// The mapping is flat, a label has no name or two labels share one, an edge names a node the graph lacks, or a
    /// value cannot be written as JSON.
    pub fn plan(&self, graph: &Graph) -> Result<Plan> {
        let names = self.names(graph)?;
        let (nodes, edges) = flat::rows(graph)?;
        let label_of: HashMap<&str, &str> = graph
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), node.label.as_str()))
            .collect();
        let end = |id: &str| {
            label_of
                .get(id)
                .and_then(|label| names.node(label))
                .cloned()
                .ok_or_else(|| Error::Dangling(id.to_owned()))
        };
        let mut by_label: BTreeMap<Ident, Vec<NodeRow>> = BTreeMap::new();
        for (node, row) in graph.nodes.iter().zip(nodes) {
            let label = names
                .node(&node.label)
                .cloned()
                .ok_or_else(|| Error::Dangling(node.id.clone()))?;
            by_label.entry(label).or_default().push(row);
        }
        let mut by_type: BTreeMap<(Ident, Ident, Ident), Vec<EdgeRow>> = BTreeMap::new();
        for (edge, row) in graph.edges.iter().zip(edges) {
            let kind = names
                .edge(&edge.label)
                .cloned()
                .ok_or_else(|| Error::Dangling(edge.label.clone()))?;
            by_type
                .entry((kind, end(&edge.from)?, end(&edge.to)?))
                .or_default()
                .push(row);
        }
        Ok(Plan {
            nodes: by_label
                .into_iter()
                .map(|(label, rows)| NodeGroup { label, rows })
                .collect(),
            edges: by_type
                .into_iter()
                .map(|((kind, from, to), rows)| EdgeGroup { kind, from, to, rows })
                .collect(),
        })
    }
}
