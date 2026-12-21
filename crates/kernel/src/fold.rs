//! The cut: which containers are visible, which hold folded ones, which have their units aggregated.

use std::collections::HashSet;

use crate::error::{Code, Error};
use crate::model::graph::Graph;
use crate::model::view::{Cut, Role, View};
use crate::tree::Tree;

/// The decisions of the cut, per graph node (only container entries are meaningful).
#[derive(Debug)]
pub(crate) struct Fold {
    /// The visible container a container belongs to: itself when visible, else its nearest visible ancestor.
    pub near: Vec<Option<usize>>,
    /// A visible container with containers folded into it.
    pub collapsed: Vec<bool>,
    /// A visible container whose units the unit budget replaced by one.
    pub aggregate: Vec<bool>,
}

/// Containers in the cut's two explicit lists, as node indices.
struct Pins {
    expanded: HashSet<usize>,
    collapsed: HashSet<usize>,
}

impl Fold {
    fn resolve(tree: &Tree, ids: &[String]) -> Result<HashSet<usize>, Error> {
        ids.iter()
            .map(|id| {
                tree.index
                    .get(id.as_str())
                    .copied()
                    .filter(|&n| tree.role[n] == Role::Container)
                    .ok_or_else(|| {
                        Error::new(
                            Code::UnknownCutNode,
                            format!("the cut names `{id}`, which is not a container of the graph"),
                        )
                    })
            })
            .collect()
    }

    /// Visible containers at one depth limit. A container is closed (its children folded) by the collapsed list, or
    /// when its children would sit at the limit unless the expanded list opens it. `order` runs parents first.
    fn visible(tree: &Tree, order: &[usize], limit: usize, pins: &Pins) -> Vec<bool> {
        let mut visible = vec![false; tree.parent.len()];
        for &c in order {
            visible[c] = tree.parent[c].is_none_or(|p| {
                let closed = pins.collapsed.contains(&p) || (!pins.expanded.contains(&p) && tree.depth[p] + 1 >= limit);
                visible[p] && !closed
            });
        }
        visible
    }

    /// Cut a validated graph: depth, then container budget, then unit budget; explicit lists beat depth.
    pub fn build(graph: &Graph, view: &View, tree: &Tree, cut: &Cut) -> Result<Self, Error> {
        let pins = Pins {
            expanded: Self::resolve(tree, &cut.expanded)?,
            collapsed: Self::resolve(tree, &cut.collapsed)?,
        };
        let n = graph.nodes.len();
        let mut order: Vec<usize> = (0..n).filter(|&c| tree.role[c] == Role::Container).collect();
        order.sort_by_key(|&c| tree.depth[c]);
        let limits = view.limits.clone().unwrap_or_default();
        let deepest = order.last().map_or(1, |&c| tree.depth[c] + 1);
        let mut limit = limits.max_depth.map_or(deepest, |d| (d as usize).max(1));
        let mut visible = Self::visible(tree, &order, limit, &pins);
        let over = |visible: &[bool]| {
            limits
                .container_budget
                .is_some_and(|budget| order.iter().filter(|&&c| visible[c]).count() > budget as usize)
        };
        while limit > 1 && over(&visible) {
            limit -= 1;
            visible = Self::visible(tree, &order, limit, &pins);
        }
        let mut near = vec![None; n];
        let mut collapsed = vec![false; n];
        for &c in &order {
            near[c] = if visible[c] {
                Some(c)
            } else {
                tree.parent[c].and_then(|p| near[p])
            };
            if let Some(v) = near[c].filter(|&v| v != c) {
                collapsed[v] = true;
            }
        }
        let aggregate = Self::aggregate(graph, tree, &near, limits.unit_budget);
        Ok(Self {
            near,
            collapsed,
            aggregate,
        })
    }

    /// Containers walked from most to fewest units, each aggregated, until the visible units fit the budget.
    fn aggregate(graph: &Graph, tree: &Tree, near: &[Option<usize>], budget: Option<u32>) -> Vec<bool> {
        let mut aggregate = vec![false; near.len()];
        let Some(budget) = budget else {
            return aggregate;
        };
        let mut count = vec![0_usize; near.len()];
        (0..near.len())
            .filter(|&u| tree.role[u] == Role::Unit)
            .filter_map(|u| tree.parent[u].and_then(|p| near[p]))
            .for_each(|c| count[c] += 1);
        let mut holders: Vec<usize> = (0..near.len()).filter(|&c| count[c] > 1).collect();
        holders.sort_by(|&a, &b| {
            count[b]
                .cmp(&count[a])
                .then_with(|| tree.path[a].cmp(&tree.path[b]))
                .then_with(|| graph.nodes[a].id.cmp(&graph.nodes[b].id))
        });
        holders
            .into_iter()
            .scan(count.iter().sum::<usize>(), |left, c| {
                (*left > budget as usize).then(|| {
                    *left -= count[c] - 1;
                    c
                })
            })
            .for_each(|c| aggregate[c] = true);
        aggregate
    }
}

#[cfg(test)]
mod tests;
