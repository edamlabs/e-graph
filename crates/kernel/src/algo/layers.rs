//! Longest-path layering over the condensation.

use crate::algo::{Components, Digraph};

impl Components {
    /// The longest chain of components each node's component leans on, down to one that leans on none: the layer the
    /// `dependency-layers` strategy gives a container, over a plain graph.
    #[must_use]
    pub fn heights(&self, graph: &Digraph) -> Vec<usize> {
        let mut layer = vec![0; self.members.len()];
        (0..self.members.len()).for_each(|g| {
            layer[g] = self.members[g]
                .iter()
                .flat_map(|&v| graph.out[v].iter())
                .filter(|&&b| self.of[b] != g)
                .map(|&b| layer[self.of[b]] + 1)
                .max()
                .unwrap_or(0);
        });
        self.of.iter().map(|&g| layer[g]).collect()
    }
}
