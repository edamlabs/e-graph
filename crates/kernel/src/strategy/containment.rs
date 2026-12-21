//! `containment`: the drawn tree is the containment itself (spec 04 §4b); a relation from a container to its own is
//! its branch, every other is a thread.

use crate::strategy::{Ground, Shape, Strategy};

/// Draws the containment: depth as level, descendants as reach.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Containment;

impl Strategy for Containment {
    fn run(&self, ground: &Ground<'_>) -> Shape {
        let n = ground.names.len();
        let parent = &ground.parent;
        let mut root: Vec<usize> = (0..n).collect();
        let mut by_depth: Vec<usize> = (0..n).collect();
        by_depth.sort_by_key(|&i| ground.depth[i]);
        for &i in &by_depth {
            root[i] = parent[i].map_or(i, |p| root[p]);
        }
        let mut reach = vec![0; n];
        let mut fan_in = vec![0; n];
        for (i, p) in by_depth.iter().rev().filter_map(|&i| Some((i, parent[i]?))) {
            reach[p] += reach[i] + 1;
            fan_in[p] += 1;
        }
        let trunk = (0..n)
            .filter(|&i| parent[i].is_none())
            .max_by(|&a, &b| ground.sizes[a].total_cmp(&ground.sizes[b]).then(b.cmp(&a)));
        Shape {
            tree_parent: parent.clone(),
            score: None,
            root,
            rank: ground.depth.clone(),
            layer: ground.depth.clone(),
            component: (0..n).collect(),
            in_cycle: vec![false; n],
            trunk,
            reach,
            fan_in,
            fan_out: parent.iter().map(|p| usize::from(p.is_some())).collect(),
            branch_weight: (0..n)
                .map(|i| {
                    parent[i]
                        .and_then(|p| ground.edges.get(&(i, p)).copied())
                        .unwrap_or(0.0)
                })
                .collect(),
            threads: ground
                .edges
                .iter()
                .filter(|&(&(a, b), _)| parent[a] != Some(b))
                .map(|(&(a, b), &w)| (a, b, w))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests;
