//! What a graph becomes in a typed store: its nodes grouped by label, its edges by type and the labels at their ends.
//!
//! The names come from [`port`]: `PascalCase` labels, `UPPER_SNAKE` types, one rule, injective or
//! refused. Every identifier a statement carries is one of these, escaped in backticks; the document's own labels stay
//! as the `label` property, so a read back returns the graph unchanged. `id` is the identity key of every label.

use std::collections::{BTreeMap, HashMap};

use kernel::model::graph::{Edge, Graph, Node};
use port::mode::Mode;
use port::names::{Ident, Kind, Names};
use port::scope::Scope;

use crate::bank::typed::{MARKER, Slot, bind};
use crate::error::{Error, Result};
use crate::ingest::flat::{EdgeRow, NodeRow};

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

/// The nodes of one label, as positions in the graph's node list: the group without a copy of its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeCut {
    pub label: Ident,
    at: Vec<u32>,
}

/// The edges of one type between the nodes of two labels, as positions in the graph's edge list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeCut {
    pub kind: Ident,
    pub from: Ident,
    pub to: Ident,
    at: Vec<u32>,
}

/// A graph cut for a typed store by position, in the same stable order as [`Plan`]: four bytes per row stand for the
/// group, and the rows are read from the graph a batch at a time, so a load holds one batch beside the graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    pub nodes: Vec<NodeCut>,
    pub edges: Vec<EdgeCut>,
}

impl NodeCut {
    /// The group's nodes, in the graph's order.
    pub fn nodes<'g>(&'g self, graph: &'g Graph) -> impl Iterator<Item = &'g Node> + 'g {
        self.at.iter().map(|&at| &graph.nodes[at as usize])
    }
}

impl EdgeCut {
    /// The group's edges, in the graph's order.
    pub fn edges<'g>(&'g self, graph: &'g Graph) -> impl Iterator<Item = &'g Edge> + 'g {
        self.at.iter().map(|&at| &graph.edges[at as usize])
    }
}

fn position(at: usize) -> Result<u32> {
    u32::try_from(at).map_err(|_| Error::Shape(format!("position {at} is past the four billion a cut indexes")))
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

    /// The graph cut by label and type, by position: nothing of its rows is copied.
    ///
    /// # Errors
    /// The mapping is flat, a label has no name or two labels share one, or an edge names a node the graph lacks.
    pub fn cut(&self, graph: &Graph) -> Result<Cut> {
        let names = self.names(graph)?;
        let node_ident = |label: &str, id: &str| names.node(label).ok_or_else(|| Error::Dangling(id.to_owned()));
        let label_of: HashMap<&str, &Ident> = graph
            .nodes
            .iter()
            .map(|node| Ok((node.id.as_str(), node_ident(&node.label, &node.id)?)))
            .collect::<Result<_>>()?;
        let end = |id: &str| label_of.get(id).copied().ok_or_else(|| Error::Dangling(id.to_owned()));
        let mut by_label: BTreeMap<&Ident, Vec<u32>> = BTreeMap::new();
        for (at, node) in graph.nodes.iter().enumerate() {
            by_label
                .entry(node_ident(&node.label, &node.id)?)
                .or_default()
                .push(position(at)?);
        }
        let mut by_type: BTreeMap<(&Ident, &Ident, &Ident), Vec<u32>> = BTreeMap::new();
        for (at, edge) in graph.edges.iter().enumerate() {
            let kind = names
                .edge(&edge.label)
                .ok_or_else(|| Error::Dangling(edge.label.clone()))?;
            by_type
                .entry((kind, end(&edge.from)?, end(&edge.to)?))
                .or_default()
                .push(position(at)?);
        }
        Ok(Cut {
            nodes: by_label
                .into_iter()
                .map(|(label, at)| NodeCut {
                    label: label.clone(),
                    at,
                })
                .collect(),
            edges: by_type
                .into_iter()
                .map(|((kind, from, to), at)| EdgeCut {
                    kind: kind.clone(),
                    from: from.clone(),
                    to: to.clone(),
                    at,
                })
                .collect(),
        })
    }

    /// The graph cut by label and type, its rows copied: [`Self::cut`] with every group's rows in hand.
    ///
    /// # Errors
    /// [`Self::cut`] refused the graph, or a value cannot be written as JSON.
    pub fn plan(&self, graph: &Graph) -> Result<Plan> {
        let cut = self.cut(graph)?;
        Ok(Plan {
            nodes: cut
                .nodes
                .iter()
                .map(|group| {
                    Ok(NodeGroup {
                        label: group.label.clone(),
                        rows: group.nodes(graph).map(NodeRow::of).collect::<Result<_>>()?,
                    })
                })
                .collect::<Result<_>>()?,
            edges: cut
                .edges
                .iter()
                .map(|group| {
                    Ok(EdgeGroup {
                        kind: group.kind.clone(),
                        from: group.from.clone(),
                        to: group.to.clone(),
                        rows: group.edges(graph).map(EdgeRow::of).collect::<Result<_>>()?,
                    })
                })
                .collect::<Result<_>>()?,
        })
    }
}

#[cfg(test)]
mod tests;
