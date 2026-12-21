//! Layers: longest-path layering over the condensation (`heights`).

use crate::algo::{Components, Digraph};

/// The longest chain of components each node's component leans on, down to one that leans on none: the layer the
/// `dependency-layers` strategy gives a container. One pass in Tarjan's order over `components` of `graph`: O(V + E).
#[must_use]
pub fn heights(graph: &Digraph, components: &Components) -> Vec<usize> {
    let mut layer = vec![0; components.members.len()];
    (0..components.members.len()).for_each(|g| {
        layer[g] = components.members[g]
            .iter()
            .flat_map(|&v| graph.out[v].iter())
            .filter(|&&b| components.of[b] != g)
            .map(|&b| layer[components.of[b]] + 1)
            .max()
            .unwrap_or(0);
    });
    components.of.iter().map(|&g| layer[g]).collect()
}
