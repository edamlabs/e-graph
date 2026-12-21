//! Roll-up: each namespace's declared aggregation of a key over a node and everything below it, folded content
//! included. One pass over the containment forest, children before parents: each node merges its own value and then
//! hands its figure to its parent once, so the work is linear in nodes whatever the depth.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use crate::model::annotation::{Aggregation, Layers, Values};
use crate::model::graph::Graph;
use crate::model::number::Number;
use crate::model::view::{Role, View};
use crate::tree::Tree;

/// A number ordered the way `f64::total_cmp` does, so scalars can sit in a sorted set.
#[derive(Debug, Clone, Copy)]
struct Total(f64);

impl PartialEq for Total {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0).is_eq()
    }
}

impl Eq for Total {}

impl PartialOrd for Total {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Total {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// A JSON scalar in a total order: null, then booleans, then numbers, then text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Scalar {
    Null,
    Bool(bool),
    Number(Total),
    Text(String),
}

impl Scalar {
    fn of(value: &Value) -> Option<Self> {
        match value {
            Value::Null => Some(Self::Null),
            Value::Bool(b) => Some(Self::Bool(*b)),
            Value::Number(n) => n.as_f64().map(|x| Self::Number(Total(x))),
            Value::String(s) => Some(Self::Text(s.clone())),
            Value::Array(_) | Value::Object(_) => None,
        }
    }

    fn into_value(self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(b) => Value::Bool(b),
            Self::Number(Total(x)) => Self::number(x),
            Self::Text(s) => Value::String(s),
        }
    }

    /// A number as the contracts write it: `3`, not `3.0`.
    fn number(x: f64) -> Value {
        serde_json::to_value(Number(x)).unwrap_or_default()
    }
}

/// The running figure of one key over a subtree.
#[derive(Debug, Clone)]
enum Figure {
    Count(u64),
    Sum(f64),
    Min(f64),
    Max(f64),
    Any(bool),
    All(bool),
    Set(BTreeSet<Scalar>),
}

impl Figure {
    /// The figure of a single value, already known to fit `how`.
    fn of(how: Aggregation, value: &Value) -> Self {
        let number = value.as_f64().unwrap_or_default();
        match how {
            Aggregation::Count => Self::Count(1),
            Aggregation::Sum => Self::Sum(number),
            Aggregation::Min => Self::Min(number),
            Aggregation::Max => Self::Max(number),
            Aggregation::Any => Self::Any(value.as_bool().unwrap_or(false)),
            Aggregation::All => Self::All(value.as_bool().unwrap_or(true)),
            Aggregation::Set => Self::Set(
                value
                    .as_array()
                    .map_or_else(|| std::slice::from_ref(value), Vec::as_slice)
                    .iter()
                    .filter_map(Scalar::of)
                    .collect(),
            ),
        }
    }

    /// Fold `other`, a figure of the same kind, into this one.
    fn merge(&mut self, other: &Self) {
        match (self, other) {
            (Self::Count(a), Self::Count(b)) => *a += b,
            (Self::Sum(a), Self::Sum(b)) => *a += b,
            (Self::Min(a), Self::Min(b)) => *a = a.min(*b),
            (Self::Max(a), Self::Max(b)) => *a = a.max(*b),
            (Self::Any(a), Self::Any(b)) => *a |= b,
            (Self::All(a), Self::All(b)) => *a &= b,
            (Self::Set(a), Self::Set(b)) => a.extend(b.iter().cloned()),
            _ => {}
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a count above 2^53 is not a count anyone will see"
    )]
    fn value(&self) -> Value {
        match self {
            Self::Count(n) => Scalar::number(*n as f64),
            Self::Sum(x) | Self::Min(x) | Self::Max(x) => Scalar::number(*x),
            Self::Any(b) | Self::All(b) => Value::Bool(*b),
            Self::Set(items) => Value::Array(items.iter().cloned().map(Scalar::into_value).collect()),
        }
    }
}

/// The roll-ups of every container and unit node that has any.
#[derive(Debug, Default)]
pub(crate) struct Rollup {
    by_node: HashMap<usize, Layers>,
}

impl Rollup {
    /// Node indices with every parent after its children: breadth first from the roots, reversed by the caller.
    fn build_order(tree: &Tree) -> Vec<usize> {
        let n = tree.parent.len();
        let (start, below) = tree.children();
        let mut order: Vec<usize> = (0..n).filter(|&i| tree.parent[i].is_none()).collect();
        let mut at = 0;
        while let Some(&node) = order.get(at) {
            order.extend_from_slice(&below[start[node]..start[node + 1]]);
            at += 1;
        }
        order
    }

    /// Roll up every key a preloaded namespace declares an aggregation for. Nothing declared, preloaded or annotated
    /// costs nothing.
    pub fn build(graph: &Graph, view: &View, tree: &Tree) -> Self {
        Self::build_wanted(graph, tree, |name| view.preloads(name))
    }

    /// Roll up every key every declared namespace aggregates, preloaded or not: what the lazy door answers.
    pub fn all(graph: &Graph, tree: &Tree) -> Self {
        Self::build_wanted(graph, tree, |_| true)
    }

    fn build_wanted(graph: &Graph, tree: &Tree, wanted: impl Fn(&str) -> bool) -> Self {
        let specs: Vec<_> = graph
            .namespaces
            .iter()
            .filter(|ns| wanted(&ns.name))
            .flat_map(|ns| {
                ns.rollup
                    .iter()
                    .map(move |(key, how)| (ns.name.as_str(), key.as_str(), *how))
            })
            .collect();
        if specs.is_empty() || graph.annotations.nodes.is_empty() {
            return Self::default();
        }
        let mut own: Vec<Option<&Layers>> = vec![None; tree.parent.len()];
        graph.annotations.nodes.iter().for_each(|(id, layers)| {
            own[tree.index[id.as_str()]] = Some(layers);
        });
        Self::build_with(&specs, tree, |node, name, key| own[node]?.get(name)?.get(key))
    }

    /// Roll up every trait the graph's intrinsics declare an aggregation for, under the intrinsics' name.
    pub fn traits(graph: &Graph, tree: &Tree) -> Self {
        let Some(intrinsics) = &graph.intrinsics else {
            return Self::default();
        };
        let specs: Vec<_> = intrinsics
            .rollup
            .iter()
            .map(|(key, how)| (intrinsics.name.as_str(), key.as_str(), *how))
            .collect();
        Self::build_with(&specs, tree, |node, _, key| graph.nodes[node].traits.get(key))
    }

    /// One linear pass per declared key: children merge into parents once, elements keep no roll-up of their own.
    fn build_with<'g>(
        specs: &[(&str, &str, Aggregation)],
        tree: &Tree,
        own: impl Fn(usize, &str, &str) -> Option<&'g Value>,
    ) -> Self {
        let n = tree.parent.len();
        let order = Self::build_order(tree);
        let mut rollup = Self::default();
        for &(name, key, how) in specs {
            let mut figures: Vec<Option<Figure>> = std::iter::repeat_with(|| None).take(n).collect();
            for &node in order.iter().rev() {
                let mine = own(node, name, key).map(|value| Figure::of(how, value));
                let slot = &mut figures[node];
                match (slot.as_mut(), mine) {
                    (Some(figure), Some(mine)) => figure.merge(&mine),
                    (None, mine) => *slot = mine,
                    (Some(_), None) => {}
                }
                if let Some(parent) = tree.parent[node] {
                    let done = figures[node].take();
                    let up = &mut figures[parent];
                    match (up.as_mut(), &done) {
                        (Some(up), Some(done)) => up.merge(done),
                        (None, done) => *up = done.clone(),
                        (Some(_), None) => {}
                    }
                    figures[node] = done;
                }
                if let (Some(figure), true) = (&figures[node], tree.role[node] != Role::Element) {
                    rollup
                        .by_node
                        .entry(node)
                        .or_default()
                        .entry(name.to_owned())
                        .or_default()
                        .insert(key.to_owned(), figure.value());
                }
            }
        }
        rollup
    }

    /// The roll-up of a node: empty when none was declared or annotated below it.
    pub fn of(&self, node: usize) -> Layers {
        self.by_node.get(&node).cloned().unwrap_or_default()
    }

    /// The roll-up of a node, borrowed: none when nothing was declared or annotated below it.
    pub fn at(&self, node: usize) -> Option<&Layers> {
        self.by_node.get(&node)
    }

    /// The roll-up of a node under one name: what the traits roll-up carries, flat.
    pub fn of_one(&self, node: usize, name: &str) -> Values {
        self.by_node
            .get(&node)
            .and_then(|layers| layers.get(name))
            .cloned()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
