//! The part of a graph a job reads: a node, or a node and everything under it.

use std::collections::{HashMap, HashSet};

use kernel::model::annotation::Depth;
use kernel::model::graph::Graph;

use crate::store::Error;

/// Cuts a graph down to what a job is about.
pub struct Slice;

impl Slice {
    /// The nodes of the slice and every edge touching one of them; nothing else.
    ///
    /// Ancestors are left out on purpose: the annotator may only write what it was handed, so a value aimed at a node
    /// above the slice is refused by the schedule as targeting no node, and `ancestors` of the slice's top is empty.
    /// An edge to a node outside stays, its far end dangling: a node annotator sees its relations whole.
    ///
    /// # Errors
    /// A node the graph does not hold.
    pub fn cut(graph: &Graph, node: &str, depth: Depth) -> Result<Graph, Error> {
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        graph
            .nodes
            .iter()
            .filter_map(|n| Some((n.parent.as_deref()?, n.id.as_str())))
            .for_each(|(parent, child)| children.entry(parent).or_default().push(child));
        let top = graph
            .nodes
            .iter()
            .find(|n| n.id == node)
            .ok_or_else(|| Error::Engine(format!("node `{node}` is not in the graph")))?;
        let mut kept: HashSet<&str> = HashSet::from([top.id.as_str()]);
        let mut stack = vec![top.id.as_str()];
        while let Some(at) = stack.pop().filter(|_| depth == Depth::Subtree) {
            for &child in children.get(at).into_iter().flatten() {
                if kept.insert(child) {
                    stack.push(child);
                }
            }
        }
        Ok(Graph {
            nodes: graph
                .nodes
                .iter()
                .filter(|n| kept.contains(n.id.as_str()))
                .cloned()
                .collect(),
            edges: graph
                .edges
                .iter()
                .filter(|e| kept.contains(e.from.as_str()) || kept.contains(e.to.as_str()))
                .cloned()
                .collect(),
            ..graph.clone()
        })
    }
}

#[cfg(test)]
mod tests;
