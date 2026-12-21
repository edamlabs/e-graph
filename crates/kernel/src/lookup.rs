//! The lazy door's index: a graph validated once, then asked per node for the extrinsic layers the projection left out.

use std::collections::{BTreeMap, HashMap, HashSet};

use foldhash::fast::RandomState;

use crate::error::{Code, Error};
use crate::load::{Load, Weights};
use crate::model::annotation::{Depth, Layers, Slice};
use crate::model::graph::{Edge, Graph, Node};
use crate::model::view::View;
use crate::rollup::Rollup;
use crate::tree::Tree;

/// A graph with its ids, its children and the roll-up of every declared namespace, built once and read per request.
#[derive(Debug)]
pub struct Lookup {
    graph: Graph,
    index: HashMap<String, usize, RandomState>,
    start: Vec<usize>,
    below: Vec<usize>,
    rollup: Rollup,
    weights: Weights,
}

impl Lookup {
    fn run_check(&self, namespaces: &[String]) -> Result<(), Error> {
        namespaces
            .iter()
            .find(|name| !self.graph.namespaces.iter().any(|ns| &ns.name == *name))
            .map_or(Ok(()), |name| {
                Err(Error::new(
                    Code::UndeclaredNamespace,
                    format!("namespace `{name}` is not declared by the graph"),
                ))
            })
    }

    fn run_keep(layers: &Layers, namespaces: &[String]) -> Layers {
        layers
            .iter()
            .filter(|(name, _)| namespaces.is_empty() || namespaces.contains(name))
            .map(|(name, values)| (name.clone(), values.clone()))
            .collect()
    }

    /// The node and everything under it, the node first, depth first.
    fn run_subtree(&self, node: usize) -> Vec<usize> {
        let mut stack = vec![node];
        let mut seen = Vec::new();
        while let Some(at) = stack.pop() {
            seen.push(at);
            stack.extend(self.below[self.start[at]..self.start[at + 1]].iter().rev());
        }
        seen
    }

    /// Validate the graph through its view and index it.
    ///
    /// # Errors
    /// Every violation [`crate::validate`] reports.
    pub fn build(graph: Graph, view: &View) -> Result<Self, Error> {
        let (index, (start, below), rollup, weights) = {
            let tree = Tree::build(&graph, view)?;
            let index = tree.index.iter().map(|(&id, &i)| (id.to_owned(), i)).collect();
            let rows = tree.children();
            let weights = Weights::build(&tree, &graph.nodes, &rows.0, &rows.1);
            (index, rows, Rollup::all(&graph, &tree), weights)
        };
        Ok(Self {
            graph,
            index,
            start,
            below,
            rollup,
            weights,
        })
    }

    /// The graph this lookup indexes.
    #[must_use]
    pub const fn graph(&self) -> &Graph {
        &self.graph
    }

    fn index_of(&self, node: &str) -> Result<&usize, Error> {
        self.index
            .get(node)
            .ok_or_else(|| Error::new(Code::UnknownNode, format!("node `{node}` is not in the graph")))
    }

    fn reach_index(&self, node: &str, depth: Depth) -> Result<Vec<usize>, Error> {
        let &at = self.index_of(node)?;
        Ok(match depth {
            Depth::Node => vec![at],
            Depth::Subtree => self.run_subtree(at),
        })
    }

    /// `node`, or `node` and everything under it, the node first, depth first.
    ///
    /// # Errors
    /// A node the graph does not hold.
    pub fn reach(&self, node: &str, depth: Depth) -> Result<Vec<&Node>, Error> {
        Ok(self
            .reach_index(node, depth)?
            .into_iter()
            .map(|at| &self.graph.nodes[at])
            .collect())
    }

    /// The nodes [`Lookup::reach`] names and the edges whose two ends are both among them, in the graph's order.
    ///
    /// # Errors
    /// A node the graph does not hold.
    pub fn cut(&self, node: &str, depth: Depth) -> Result<(Vec<&Node>, Vec<&Edge>), Error> {
        let reached = self.reach_index(node, depth)?;
        let inside: HashSet<&str, RandomState> = reached.iter().map(|&at| self.graph.nodes[at].id.as_str()).collect();
        let edges = self
            .graph
            .edges
            .iter()
            .filter(|edge| inside.contains(edge.from.as_str()) && inside.contains(edge.to.as_str()))
            .collect();
        Ok((reached.into_iter().map(|at| &self.graph.nodes[at]).collect(), edges))
    }

    /// What `node`, or `node` and everything under it, weighs: node count, nodes per level and the bytes their locators
    /// span. Answered from tables built once, never by walking the subtree.
    ///
    /// # Errors
    /// A node the graph does not hold.
    pub fn load(&self, node: &str, depth: Depth) -> Result<Load, Error> {
        let &at = self.index_of(node)?;
        Ok(match depth {
            Depth::Node => Weights::alone(&self.graph.nodes[at]),
            Depth::Subtree => self.weights.at(at),
        })
    }

    /// The extrinsic layers and roll-ups of `node`, or of every node under it, kept to `namespaces` (all when empty).
    ///
    /// # Errors
    /// A node the graph does not hold, a namespace it does not declare.
    pub fn run(&self, node: &str, depth: Depth, namespaces: &[String]) -> Result<Slice, Error> {
        self.run_check(namespaces)?;
        let reached = self.reach_index(node, depth)?;
        let own = &self.graph.annotations.nodes;
        let pick = |i: usize, layers: Option<&Layers>| {
            let kept = Self::run_keep(layers?, namespaces);
            (!kept.is_empty()).then(|| (self.graph.nodes[i].id.clone(), kept))
        };
        let layers: BTreeMap<String, Layers> = reached
            .iter()
            .filter_map(|&i| pick(i, own.get(&self.graph.nodes[i].id)))
            .collect();
        let rollups: BTreeMap<String, Layers> = reached.iter().filter_map(|&i| pick(i, self.rollup.at(i))).collect();
        Ok(Slice {
            node: node.to_owned(),
            layers,
            rollups,
        })
    }
}

#[cfg(test)]
mod tests;
