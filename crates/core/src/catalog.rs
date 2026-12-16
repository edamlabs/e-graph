//! Which nodes the projection lists and in which order; the map from node to projection index.

use std::cmp::Ordering;

use crate::model::graph::Graph;
use crate::model::view::{Role, View};
use crate::tree::Tree;

/// Listed nodes in contract order, and every node's projection slot.
#[derive(Debug)]
pub(crate) struct Catalog {
    pub containers: Vec<usize>,
    pub units: Vec<usize>,
    pub elements: Vec<usize>,
    /// Projection index of a listed container node, of a unit node, of an element node.
    pub slot: Vec<Option<usize>>,
    /// Projection container of any node: itself when listed, else its nearest listed container ancestor.
    pub container: Vec<Option<usize>>,
    /// Projection unit of a unit or element node.
    pub unit: Vec<Option<usize>>,
}

impl Catalog {
    fn order_containers(graph: &Graph, tree: &Tree, listed: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut containers: Vec<usize> = (0..graph.nodes.len())
            .filter(|&n| tree.role[n] == Role::Container && listed(n))
            .collect();
        containers.sort_by(|&a, &b| {
            tree.path[a]
                .cmp(&tree.path[b])
                .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
        });
        containers
    }

    fn order_units(graph: &Graph, tree: &Tree, slot: &[Option<usize>]) -> Vec<usize> {
        let mut units: Vec<usize> = (0..graph.nodes.len()).filter(|&n| tree.role[n] == Role::Unit).collect();
        let owner = |n: usize| tree.parent[n].and_then(|p| slot[p]);
        units.sort_by(|&a, &b| {
            owner(a)
                .cmp(&owner(b))
                .then_with(|| graph.nodes[a].name.cmp(&graph.nodes[b].name))
                .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
        });
        units
    }

    fn order_elements(graph: &Graph, view: &View, tree: &Tree, slot: &[Option<usize>]) -> Vec<usize> {
        let mut elements: Vec<usize> = (0..graph.nodes.len())
            .filter(|&n| tree.role[n] == Role::Element)
            .collect();
        let owner = |n: usize| tree.parent[n].and_then(|p| slot[p]);
        let order = |n: usize| graph.nodes[n].metric(view.metrics.element_order.as_deref());
        elements.sort_by(|&a, &b| {
            owner(a)
                .cmp(&owner(b))
                .then_with(|| order(a).total_cmp(&order(b)))
                .then_with(|| graph.nodes[a].name.cmp(&graph.nodes[b].name))
                .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
                .then(Ordering::Equal)
        });
        elements
    }

    /// The catalog of a validated graph. `all` lists every container; otherwise only those with units of their own.
    pub fn build(graph: &Graph, view: &View, tree: &Tree, all: bool) -> Self {
        let n = graph.nodes.len();
        let mut owns = vec![false; n];
        (0..n)
            .filter(|&u| tree.role[u] == Role::Unit)
            .filter_map(|u| tree.parent[u])
            .for_each(|c| owns[c] = true);
        let containers = Self::order_containers(graph, tree, |c| all || owns[c]);
        let mut slot = vec![None; n];
        containers.iter().enumerate().for_each(|(i, &c)| slot[c] = Some(i));
        let units = Self::order_units(graph, tree, &slot);
        units.iter().enumerate().for_each(|(i, &u)| slot[u] = Some(i));
        let elements = Self::order_elements(graph, view, tree, &slot);
        elements.iter().enumerate().for_each(|(i, &e)| slot[e] = Some(i));
        let mut container = vec![None; n];
        let mut unit = vec![None; n];
        (0..n).for_each(|node| {
            let mut at = Some(node);
            while let Some(a) = at.filter(|&a| !(tree.role[a] == Role::Container && slot[a].is_some())) {
                at = tree.parent[a];
            }
            container[node] = at.and_then(|a| slot[a]);
            unit[node] = match tree.role[node] {
                Role::Unit => slot[node],
                Role::Element => tree.parent[node].and_then(|p| slot[p]),
                Role::Container => None,
            };
        });
        Self {
            containers,
            units,
            elements,
            slot,
            container,
            unit,
        }
    }
}
