//! The directed graph every algorithm of the tree reads.

/// A directed graph over `0..n`: each node's distinct targets and sources, ascending.
#[derive(Debug, Clone)]
pub struct Digraph {
    pub(super) out: Vec<Vec<usize>>,
    pub(super) inn: Vec<Vec<usize>>,
}

impl Digraph {
    /// The graph of `n` nodes and these `(from, to)` edges; a repeated edge counts once.
    #[must_use]
    pub fn new(n: usize, edges: impl IntoIterator<Item = (usize, usize)>) -> Self {
        let mut out = vec![Vec::new(); n];
        edges.into_iter().for_each(|(from, to)| out[from].push(to));
        for targets in &mut out {
            targets.sort_unstable();
            targets.dedup();
        }
        let mut inn = vec![Vec::new(); n];
        out.iter()
            .enumerate()
            .for_each(|(from, targets)| targets.iter().for_each(|&to| inn[to].push(from)));
        Self { out, inn }
    }

    /// How many nodes lean on `node`.
    #[must_use]
    pub fn fan_in(&self, node: usize) -> usize {
        self.inn[node].len()
    }

    /// How many nodes `node` leans on.
    #[must_use]
    pub fn fan_out(&self, node: usize) -> usize {
        self.out[node].len()
    }
}
