//! `dependency-layers`: Tarjan cycle groups, condensation layers, reach, trunk, branch growth, height ranks.
//! The method is the Atlas 3D view of Archify (<https://github.com/tt-a1i/archify>), reimplemented from its description.

use std::cmp::Ordering;

use fixedbitset::FixedBitSet;
use petgraph::algo::tarjan_scc;
use petgraph::graph::{DiGraph, NodeIndex};

use crate::strategy::{Ground, Shape, Strategy};

/// Grows the tree from the most relied-upon container along the strongest relations.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layers;

/// Adjacency of the container graph, both directions, targets ascending.
struct Adjacency {
    out: Vec<Vec<(usize, f64)>>,
    inn: Vec<Vec<(usize, f64)>>,
}

impl Adjacency {
    fn new(ground: &Ground<'_>) -> Self {
        let n = ground.names.len();
        let mut out = vec![Vec::new(); n];
        let mut inn = vec![Vec::new(); n];
        ground.edges.iter().for_each(|(&(a, b), &w)| {
            out[a].push((b, w));
            inn[b].push((a, w));
        });
        Self { out, inn }
    }
}

/// Cycle groups in Tarjan's reverse topological order: a group's dependencies come before it.
struct Groups {
    of: Vec<usize>,
    members: Vec<Vec<usize>>,
}

impl Groups {
    fn new(n: usize, adjacency: &Adjacency) -> Self {
        let mut graph: DiGraph<(), ()> = DiGraph::with_capacity(n, 0);
        (0..n).for_each(|_| {
            graph.add_node(());
        });
        for (a, targets) in adjacency.out.iter().enumerate() {
            for &(b, _) in targets {
                graph.add_edge(NodeIndex::new(a), NodeIndex::new(b), ());
            }
        }
        let members: Vec<Vec<usize>> = tarjan_scc(&graph)
            .into_iter()
            .map(|group| {
                let mut ids: Vec<usize> = group.into_iter().map(NodeIndex::index).collect();
                ids.sort_unstable();
                ids
            })
            .collect();
        let mut of = vec![0; n];
        members
            .iter()
            .enumerate()
            .for_each(|(g, ids)| ids.iter().for_each(|&v| of[v] = g));
        Self { of, members }
    }

    /// Longest chain down to a group with no outgoing relation, one pass in Tarjan order.
    fn layers(&self, adjacency: &Adjacency) -> Vec<usize> {
        let mut layer = vec![0; self.members.len()];
        (0..self.members.len()).for_each(|g| {
            layer[g] = self.members[g]
                .iter()
                .flat_map(|&v| adjacency.out[v].iter())
                .filter(|&&(b, _)| self.of[b] != g)
                .map(|&(b, _)| layer[self.of[b]] + 1)
                .max()
                .unwrap_or(0);
        });
        layer
    }

    /// Containers that reach each container, itself excluded: ancestor sets over the condensation, as bitsets.
    fn reach(&self, n: usize, adjacency: &Adjacency) -> Vec<usize> {
        let mut ancestors: Vec<FixedBitSet> = vec![FixedBitSet::with_capacity(n); self.members.len()];
        (0..self.members.len()).rev().for_each(|g| {
            let mut set = FixedBitSet::with_capacity(n);
            self.members[g]
                .iter()
                .flat_map(|&v| adjacency.inn[v].iter())
                .map(|&(a, _)| self.of[a])
                .filter(|&h| h != g)
                .for_each(|h| {
                    set.union_with(&ancestors[h]);
                    self.members[h].iter().for_each(|&m| set.insert(m));
                });
            ancestors[g] = set;
        });
        (0..n)
            .map(|v| ancestors[self.of[v]].count_ones(..) + self.members[self.of[v]].len() - 1)
            .collect()
    }
}

/// The tree as it grows: parents, roots and the order of entry.
struct Growth {
    parent: Vec<Option<usize>>,
    root: Vec<usize>,
    order: Vec<usize>,
    inside: Vec<bool>,
}

impl Growth {
    fn plant(&mut self, root: usize) {
        self.root[root] = root;
        self.inside[root] = true;
        self.order.push(root);
    }

    /// Repeatedly attach the outside container with the strongest relation to the tree. Ties: larger `reach` of the
    /// target, smaller name, smaller container index, then the edge whose first unit link comes first (Archify's
    /// edge order: `buildAtlas` sorts file edges, so its first-seen target is this one), then smaller target index.
    fn grow(&mut self, ground: &Ground<'_>, adjacency: &Adjacency, reach: &[usize]) {
        let better = |(m, x, w): (usize, usize, f64), (bm, bx, bw): (usize, usize, f64)| {
            w.total_cmp(&bw)
                .then_with(|| reach[x].cmp(&reach[bx]))
                .then_with(|| ground.names[bm].cmp(ground.names[m]))
                .then_with(|| bm.cmp(&m))
                .then_with(|| ground.first.get(&(bm, bx)).cmp(&ground.first.get(&(m, x))))
                .then_with(|| bx.cmp(&x))
                == Ordering::Greater
        };
        while let Some((m, x, _)) = (0..adjacency.out.len())
            .filter(|&m| !self.inside[m])
            .flat_map(|m| {
                adjacency.out[m]
                    .iter()
                    .filter(|&&(x, _)| self.inside[x])
                    .map(move |&(x, w)| (m, x, w))
            })
            .fold(None, |best: Option<(usize, usize, f64)>, candidate| match best {
                Some(b) if !better(candidate, b) => Some(b),
                _ => Some(candidate),
            })
        {
            self.parent[m] = Some(x);
            self.root[m] = self.root[x];
            self.inside[m] = true;
            self.order.push(m);
        }
    }
}

impl Layers {
    /// Highest `reach`, then `fan_in`, then size; the smallest index on a full tie.
    fn trunk(reach: &[usize], fan_in: &[usize], sizes: &[f64]) -> Option<usize> {
        (0..reach.len()).reduce(|best, v| {
            let key = reach[v]
                .cmp(&reach[best])
                .then(fan_in[v].cmp(&fan_in[best]))
                .then(sizes[v].total_cmp(&sizes[best]));
            if key == Ordering::Greater { v } else { best }
        })
    }

    /// Next ground root: prefer containers leaning on no other outside group; then highest `reach`, size, lowest index.
    fn next_root(
        growth: &Growth,
        adjacency: &Adjacency,
        groups: &Groups,
        reach: &[usize],
        sizes: &[f64],
    ) -> Option<usize> {
        let rest: Vec<usize> = (0..reach.len()).filter(|&v| !growth.inside[v]).collect();
        let free: Vec<usize> = rest
            .iter()
            .copied()
            .filter(|&v| {
                !adjacency.out[v]
                    .iter()
                    .any(|&(b, _)| !growth.inside[b] && groups.of[b] != groups.of[v])
            })
            .collect();
        let pool = if free.is_empty() { rest } else { free };
        pool.into_iter().reduce(|best, v| {
            if reach[v].cmp(&reach[best]).then(sizes[v].total_cmp(&sizes[best])) == Ordering::Greater {
                v
            } else {
                best
            }
        })
    }
}

impl Strategy for Layers {
    fn run(&self, ground: &Ground<'_>) -> Shape {
        let n = ground.names.len();
        let adjacency = Adjacency::new(ground);
        let groups = Groups::new(n, &adjacency);
        let group_layer = groups.layers(&adjacency);
        let reach = groups.reach(n, &adjacency);
        let fan_in: Vec<usize> = adjacency.inn.iter().map(Vec::len).collect();
        let fan_out: Vec<usize> = adjacency.out.iter().map(Vec::len).collect();
        let trunk = Self::trunk(&reach, &fan_in, &ground.sizes);
        let mut growth = Growth {
            parent: vec![None; n],
            root: (0..n).collect(),
            order: Vec::with_capacity(n),
            inside: vec![false; n],
        };
        let mut next = trunk;
        while let Some(root) = next {
            growth.plant(root);
            growth.grow(ground, &adjacency, &reach);
            next = Self::next_root(&growth, &adjacency, &groups, &reach, &ground.sizes);
        }
        let layer: Vec<usize> = (0..n).map(|v| group_layer[groups.of[v]]).collect();
        let mut rank = vec![0; n];
        growth.order.iter().for_each(|&m| {
            rank[m] = growth.parent[m].map_or(0, |p| {
                if groups.of[m] == groups.of[p] {
                    rank[p] + 1
                } else {
                    (rank[p] + 1).max(layer[m].saturating_sub(layer[growth.root[m]]))
                }
            });
        });
        let weight = |a: usize, b: usize| ground.edges.get(&(a, b)).copied().unwrap_or(0.0);
        Shape {
            branch_weight: (0..n).map(|m| growth.parent[m].map_or(0.0, |p| weight(m, p))).collect(),
            threads: ground
                .edges
                .iter()
                .filter(|&(&(a, b), _)| growth.parent[a] != Some(b))
                .map(|(&(a, b), &w)| (a, b, w))
                .collect(),
            in_cycle: (0..n).map(|v| groups.members[groups.of[v]].len() > 1).collect(),
            component: groups.of,
            tree_parent: growth.parent,
            root: growth.root,
            rank,
            layer,
            trunk,
            reach,
            fan_in,
            fan_out,
        }
    }
}
