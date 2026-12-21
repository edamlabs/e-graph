//! The basic retrieval every driver answers over a typed, scoped ingest: five typed questions, typed answers.
//!
//! It is there to verify what an ingest wrote, not to rival an engine's own clients. A request names labels and types
//! as the document does (`Module`, `imports`); the driver turns them into [`crate::names::Ident`]s through its mapping, so
//! no request text reaches a statement. [`Reference`] answers the same questions from the graph in process: what every
//! driver is held equal to.

pub mod reference;

use std::collections::BTreeSet;
use std::fmt;

use kernel::model::annotation::Annotations;
use kernel::model::graph::{Edge, Graph, Node, SCHEMA};

use crate::names::NamingError;

pub use reference::Reference;

/// Which way an edge is followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    /// From the node to the nodes it points at.
    Out,
    /// From the node to the nodes that point at it.
    In,
    /// Either way.
    Both,
}

/// How far a subgraph reaches: one to [`Hops::MAX`] edges from its centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hops(u8);

impl Hops {
    /// The farthest a subgraph reaches: past it a hub pulls in most of the graph.
    pub const MAX: u8 = 3;

    /// `hops` edges away.
    ///
    /// # Errors
    /// Zero, or more than [`Hops::MAX`].
    pub fn new(hops: u8) -> Result<Self, NamingError> {
        (1..=Self::MAX)
            .contains(&hops)
            .then_some(Self(hops))
            .ok_or(NamingError::Hops(hops))
    }

    /// The number of edges.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// A question about what an ingest wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retrieve {
    /// The node `id`, with its label and properties.
    Lookup { id: String },
    /// The ids one edge from `id`, in `direction`, over edges of `kind` when given.
    Neighbours {
        id: String,
        direction: Direction,
        kind: Option<String>,
    },
    /// The id pairs an edge of `kind` joins from a node labelled `from` to a node labelled `to`; with `name`, only
    /// those whose `to` node has that name.
    Pattern {
        from: String,
        kind: String,
        to: String,
        name: Option<String>,
    },
    /// The shortest path by hops, following edge direction, from `from` to `to`.
    Path { from: String, to: String },
    /// The nodes within `hops` of `id` (following `direction`) and every edge between them, as a `graph/0.1` subset.
    Subgraph {
        id: String,
        hops: Hops,
        direction: Direction,
    },
}

/// The five questions, by what they ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shape {
    Lookup,
    Neighbours,
    Pattern,
    Path,
    Subgraph,
}

impl Shape {
    /// Every question.
    pub const ALL: [Self; 5] = [
        Self::Lookup,
        Self::Neighbours,
        Self::Pattern,
        Self::Path,
        Self::Subgraph,
    ];

    /// The word in a report and in `compat.toml`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lookup => "lookup",
            Self::Neighbours => "neighbours",
            Self::Pattern => "pattern",
            Self::Path => "path",
            Self::Subgraph => "subgraph",
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Retrieve {
    /// Which question this is.
    #[must_use]
    pub const fn shape(&self) -> Shape {
        match self {
            Self::Lookup { .. } => Shape::Lookup,
            Self::Neighbours { .. } => Shape::Neighbours,
            Self::Pattern { .. } => Shape::Pattern,
            Self::Path { .. } => Shape::Path,
            Self::Subgraph { .. } => Shape::Subgraph,
        }
    }
}

/// A walk along edges: the ids from the first node to the last, at least one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path(Vec<String>);

impl Path {
    /// The walk through `ids`, in order; `None` when there is none.
    #[must_use]
    pub fn new(ids: Vec<String>) -> Option<Self> {
        (!ids.is_empty()).then_some(Self(ids))
    }

    /// The ids, first to last.
    #[must_use]
    pub fn ids(&self) -> &[String] {
        &self.0
    }

    /// How many edges it takes.
    #[must_use]
    pub const fn length(&self) -> usize {
        self.0.len() - 1
    }
}

/// What a [`Retrieve`] returns, one variant per question.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// [`Retrieve::Lookup`]: the node, or none.
    Node(Option<Node>),
    /// [`Retrieve::Neighbours`]: the ids.
    Ids(BTreeSet<String>),
    /// [`Retrieve::Pattern`]: the id pairs.
    Pairs(BTreeSet<(String, String)>),
    /// [`Retrieve::Path`]: a shortest path, or none when `to` is out of reach.
    Path(Option<Path>),
    /// [`Retrieve::Subgraph`]: the nodes and the edges among them, ordered by id and by ends.
    Subgraph(Graph),
}

impl Answer {
    /// How much the answer holds: one for a node found, the ids, the pairs, the nodes on a path or in a subgraph.
    #[must_use]
    pub fn size(&self) -> usize {
        match self {
            Self::Node(node) => usize::from(node.is_some()),
            Self::Ids(ids) => ids.len(),
            Self::Pairs(pairs) => pairs.len(),
            Self::Path(path) => path.as_ref().map_or(0, |path| path.ids().len()),
            Self::Subgraph(graph) => graph.nodes.len(),
        }
    }

    /// A `graph/0.1` holding only `nodes` and `edges`, in the order every driver and the oracle agree on: nodes by id,
    /// edges by ends, label and weight.
    #[must_use]
    pub fn subgraph(mut nodes: Vec<Node>, mut edges: Vec<Edge>) -> Self {
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        edges.sort_by(|a, b| {
            (&a.from, &a.to, &a.label)
                .cmp(&(&b.from, &b.to, &b.label))
                .then(a.weight.total_cmp(&b.weight))
        });
        Self::Subgraph(Graph {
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
}

#[cfg(test)]
mod tests;
