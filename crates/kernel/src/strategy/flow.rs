//! `flow`: a process drawn by generations (spec 04 §4c). `A → B` means B follows A; a loop is cut at its back-edge
//! and drawn as a thread, never hidden. Over the forward DAG reversed, heights are generations and ancestors are each
//! step's downstream, so the layering and the reach of `algo` serve unchanged.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crate::algo::Digraph;
use crate::algo::components::scc;
use crate::algo::layers::heights;
use crate::algo::traversal::{back_edges, reach};
use crate::strategy::{Ground, Shape, Strategy};

/// Grows the tree forward from each step with no predecessor, every step hung from its heaviest forward predecessor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flow<'v> {
    /// The labels that link steps.
    pub relations: &'v [String],
}

impl Flow<'_> {
    /// Each step's heaviest forward predecessor; ties: the latest generation, then the smallest index.
    fn parents(ground: &Ground<'_>, forward: &[(usize, usize)], layer: &[usize]) -> Vec<Option<usize>> {
        let mut parent: Vec<Option<usize>> = vec![None; ground.names.len()];
        for &(a, b) in forward {
            let key = |p: usize| (ground.edges[&(p, b)], layer[p], Reverse(p));
            let better = parent[b].is_none_or(|p| {
                let (best, now) = (key(p), key(a));
                now.0
                    .total_cmp(&best.0)
                    .then(now.1.cmp(&best.1))
                    .then(now.2.cmp(&best.2))
                    .is_gt()
            });
            if better {
                parent[b] = Some(a);
            }
        }
        parent
    }
}

impl Strategy for Flow<'_> {
    fn run(&self, ground: &Ground<'_>) -> Shape {
        let n = ground.names.len();
        let all = Digraph::new(n, ground.edges.keys().copied());
        let back: BTreeSet<(usize, usize)> = back_edges(&all).into_iter().collect();
        let forward: Vec<(usize, usize)> = ground.edges.keys().copied().filter(|e| !back.contains(e)).collect();
        let reversed = Digraph::new(n, forward.iter().map(|&(a, b)| (b, a)));
        let steps = scc(&reversed);
        let layer = heights(&reversed, &steps);
        let reach = reach(&reversed, &steps);
        let parent = Self::parents(ground, &forward, &layer);
        let mut by_layer: Vec<usize> = (0..n).collect();
        by_layer.sort_by_key(|&i| layer[i]);
        let mut root: Vec<usize> = (0..n).collect();
        for &i in &by_layer {
            root[i] = parent[i].map_or(i, |p| root[p]);
        }
        let groups = scc(&all);
        let trunk = (0..n).filter(|&i| parent[i].is_none()).max_by(|&a, &b| {
            reach[a]
                .cmp(&reach[b])
                .then(ground.sizes[a].total_cmp(&ground.sizes[b]))
                .then(b.cmp(&a))
        });
        Shape {
            rank: (0..n).map(|i| layer[i] - layer[root[i]]).collect(),
            in_cycle: groups.of.iter().map(|&g| groups.members[g].len() > 1).collect(),
            component: groups.of,
            trunk,
            reach,
            fan_in: (0..n).map(|i| all.fan_out(i)).collect(),
            fan_out: (0..n).map(|i| all.fan_in(i)).collect(),
            branch_weight: (0..n)
                .map(|i| parent[i].map_or(0.0, |p| ground.edges[&(p, i)]))
                .collect(),
            threads: ground
                .edges
                .iter()
                .filter(|&(&(a, b), _)| parent[b] != Some(a))
                .map(|(&(a, b), &w)| (a, b, w))
                .collect(),
            tree_parent: parent,
            score: None,
            root,
            layer,
        }
    }

    fn relations(&self) -> Option<&[String]> {
        Some(self.relations)
    }
}

#[cfg(test)]
mod tests;
