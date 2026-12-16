//! Which nodes the projection lists and in which order; the map from node to projection index.

use std::cmp::Ordering;

use crate::fold::Fold;
use crate::model::graph::Graph;
use crate::model::view::{Role, View};
use crate::tree::Tree;

/// The single unit that stands for every unit of a container the unit budget aggregated.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Aggregate {
    /// The container node that owns the aggregated unit.
    pub owner: usize,
    pub count: usize,
    pub size: f64,
}

/// Listed nodes in contract order, and every node's projection slot.
#[derive(Debug)]
pub(crate) struct Catalog {
    pub containers: Vec<usize>,
    /// One node per listed unit; an aggregated container keeps only its first unit, as the carrier.
    pub units: Vec<usize>,
    /// Parallel to `units`: what the unit stands for when it is an aggregate.
    pub aggregate: Vec<Option<Aggregate>>,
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

    /// `nodes` ordered by owner, then by `within`. Owners are bucketed with a cheap integer sort first, so the costly
    /// string comparisons of `within` stay inside small buckets: O(n log n) on integers, then O(Σ kᵢ log kᵢ).
    fn order_within(
        nodes: Vec<usize>,
        owner: impl Fn(usize) -> Option<usize>,
        within: impl Fn(usize, usize) -> Ordering,
    ) -> Vec<usize> {
        let mut keyed: Vec<(Option<usize>, usize)> = nodes.into_iter().map(|n| (owner(n), n)).collect();
        keyed.sort_unstable();
        keyed
            .chunk_by_mut(|x, y| x.0 == y.0)
            .for_each(|bucket| bucket.sort_by(|x, y| within(x.1, y.1)));
        keyed.into_iter().map(|(_, n)| n).collect()
    }

    fn order_units(graph: &Graph, tree: &Tree, fold: &Fold, slot: &[Option<usize>]) -> Vec<usize> {
        let units = (0..graph.nodes.len()).filter(|&n| tree.role[n] == Role::Unit).collect();
        Self::order_within(
            units,
            |n| tree.parent[n].and_then(|p| fold.near[p]).and_then(|v| slot[v]),
            |a, b| {
                graph.nodes[a]
                    .name
                    .cmp(&graph.nodes[b].name)
                    .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
            },
        )
    }

    fn order_elements(graph: &Graph, view: &View, tree: &Tree, fold: &Fold, slot: &[Option<usize>]) -> Vec<usize> {
        let aggregated = |n: usize| {
            tree.parent[n]
                .and_then(|u| tree.parent[u])
                .and_then(|c| fold.near[c])
                .is_some_and(|v| fold.aggregate[v])
        };
        let elements = (0..graph.nodes.len())
            .filter(|&n| tree.role[n] == Role::Element && !aggregated(n))
            .collect();
        let by = view.metrics.element_order.as_deref();
        let rank: Vec<f64> = graph.nodes.iter().map(|node| node.metric(by)).collect();
        Self::order_within(
            elements,
            |n| tree.parent[n].and_then(|p| slot[p]),
            |a, b| {
                rank[a]
                    .total_cmp(&rank[b])
                    .then_with(|| graph.nodes[a].name.cmp(&graph.nodes[b].name))
                    .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
            },
        )
    }

    /// The catalog of a validated graph cut by `fold`. `all` lists every visible container; otherwise only those
    /// with units of their own once the folded ones have handed theirs up.
    pub fn build(graph: &Graph, view: &View, tree: &Tree, fold: &Fold, all: bool) -> Self {
        let n = graph.nodes.len();
        let unit_size = view.metrics.unit_size.as_deref();
        let holder = |u: usize| tree.parent[u].and_then(|p| fold.near[p]);
        let mut owns = vec![false; n];
        (0..n)
            .filter(|&u| tree.role[u] == Role::Unit)
            .filter_map(holder)
            .for_each(|c| owns[c] = true);
        let containers = Self::order_containers(graph, tree, |c| fold.near[c] == Some(c) && (all || owns[c]));
        let mut slot = vec![None; n];
        containers.iter().enumerate().for_each(|(i, &c)| slot[c] = Some(i));
        let sorted = Self::order_units(graph, tree, fold, &slot);
        let mut carrier: Vec<Option<usize>> = vec![None; n];
        let mut totals: Vec<(usize, f64)> = vec![(0, 0.0); n];
        sorted
            .iter()
            .filter_map(|&u| holder(u).map(|c| (u, c)))
            .for_each(|(u, c)| {
                carrier[c].get_or_insert(u);
                totals[c].0 += 1;
                totals[c].1 += graph.nodes[u].metric(unit_size);
            });
        let units: Vec<usize> = sorted
            .iter()
            .copied()
            .filter(|&u| holder(u).is_none_or(|c| !fold.aggregate[c] || carrier[c] == Some(u)))
            .collect();
        let aggregate = units
            .iter()
            .map(|&u| {
                holder(u).filter(|&c| fold.aggregate[c]).map(|c| Aggregate {
                    owner: c,
                    count: totals[c].0,
                    size: totals[c].1,
                })
            })
            .collect();
        units.iter().enumerate().for_each(|(i, &u)| slot[u] = Some(i));
        for &u in &sorted {
            if let Some(c) = holder(u).filter(|&c| fold.aggregate[c]) {
                slot[u] = carrier[c].and_then(|rep| slot[rep]);
            }
        }
        let elements = Self::order_elements(graph, view, tree, fold, &slot);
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
            aggregate,
            elements,
            slot,
            container,
            unit,
        }
    }
}
