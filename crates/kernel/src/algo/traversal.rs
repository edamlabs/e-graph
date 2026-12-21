//! Walks along the edges: breadth-first depths from a source, depth-first back-edges, and transitive reach.

use fixedbitset::FixedBitSet;

use crate::algo::{Components, Digraph};

/// Where a node stands in a depth-first search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    New,
    Open,
    Done,
}

impl Digraph {
    /// The edges that close a loop on one iterative depth-first search, sorted: it starts at the nodes with no incoming
    /// edge, ascending, then at any node still unvisited, ascending, and takes successors ascending. Without them the
    /// graph is acyclic. O(V + E).
    #[must_use]
    pub fn back_edges(&self) -> Vec<(usize, usize)> {
        let n = self.out.len();
        let mut mark = vec![Mark::New; n];
        let mut back = Vec::new();
        for start in (0..n).filter(|&v| self.inn[v].is_empty()).chain(0..n) {
            if mark[start] != Mark::New {
                continue;
            }
            mark[start] = Mark::Open;
            let mut stack = vec![(start, 0)];
            while let Some(top) = stack.last_mut() {
                let (v, next) = *top;
                let Some(&w) = self.out[v].get(next) else {
                    mark[v] = Mark::Done;
                    stack.pop();
                    continue;
                };
                top.1 += 1;
                match mark[w] {
                    Mark::New => {
                        mark[w] = Mark::Open;
                        stack.push((w, 0));
                    }
                    Mark::Open => back.push((v, w)),
                    Mark::Done => {}
                }
            }
        }
        back.sort_unstable();
        back
    }

    /// The hops from `source` to every node along the edges, breadth first; `None` where it cannot be reached.
    #[must_use]
    pub fn depths(&self, source: usize) -> Vec<Option<usize>> {
        let mut depth = vec![None; self.out.len()];
        depth[source] = Some(0);
        let mut frontier = vec![source];
        let mut hops = 0;
        while !frontier.is_empty() {
            hops += 1;
            frontier = frontier
                .iter()
                .flat_map(|&v| self.out[v].iter().copied())
                .filter(|&w| depth[w].is_none())
                .collect();
            frontier.sort_unstable();
            frontier.dedup();
            for &w in &frontier {
                depth[w] = Some(hops);
            }
        }
        depth
    }
}

impl Components {
    /// The nodes that lean on each node, directly or through others, itself excluded: ancestor sets over the
    /// condensation, as bitsets.
    #[must_use]
    pub fn reach(&self, graph: &Digraph) -> Vec<usize> {
        let n = self.of.len();
        let mut ancestors: Vec<FixedBitSet> = vec![FixedBitSet::with_capacity(n); self.members.len()];
        (0..self.members.len()).rev().for_each(|g| {
            let mut set = FixedBitSet::with_capacity(n);
            self.members[g]
                .iter()
                .flat_map(|&v| graph.inn[v].iter())
                .map(|&a| self.of[a])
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
