//! Walks along the edges: breadth-first depths from a source, and transitive reach.

use fixedbitset::FixedBitSet;

use crate::algo::{Components, Digraph};

impl Digraph {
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
