//! The directed graph every algorithm of the tree reads.

/// A directed graph over `0..n`: each node's distinct targets and sources, ascending, and the weight of each edge,
/// parallel to the targets (1 unless the graph was built weighted).
#[derive(Debug, Clone)]
pub struct Digraph {
    pub(super) out: Vec<Vec<usize>>,
    pub(super) inn: Vec<Vec<usize>>,
    pub(super) weight: Vec<Vec<f64>>,
}

impl Digraph {
    /// The graph of `n` nodes and these `(from, to)` edges, each of weight 1; a repeated edge counts once.
    #[must_use]
    pub fn new(n: usize, edges: impl IntoIterator<Item = (usize, usize)>) -> Self {
        let mut out = vec![Vec::new(); n];
        edges.into_iter().for_each(|(from, to)| out[from].push(to));
        for targets in &mut out {
            targets.sort_unstable();
            targets.dedup();
        }
        let weight = out.iter().map(|targets| vec![1.0; targets.len()]).collect();
        Self::with(out, weight)
    }

    /// The graph of `n` nodes and these `(from, to, weight)` edges; the weights of a repeated edge add up.
    #[must_use]
    pub fn weighted(n: usize, edges: impl IntoIterator<Item = (usize, usize, f64)>) -> Self {
        let mut listed: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        edges.into_iter().for_each(|(from, to, w)| listed[from].push((to, w)));
        let (mut out, mut weight) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for mut targets in listed {
            targets.sort_unstable_by_key(|&(to, _)| to);
            let runs: Vec<(usize, f64)> = targets
                .chunk_by(|a, b| a.0 == b.0)
                .map(|run| (run[0].0, run.iter().map(|&(_, w)| w).sum()))
                .collect();
            out.push(runs.iter().map(|&(to, _)| to).collect());
            weight.push(runs.iter().map(|&(_, w)| w).collect());
        }
        Self::with(out, weight)
    }

    fn with(out: Vec<Vec<usize>>, weight: Vec<Vec<f64>>) -> Self {
        let mut inn = vec![Vec::new(); out.len()];
        out.iter()
            .enumerate()
            .for_each(|(from, targets)| targets.iter().for_each(|&to| inn[to].push(from)));
        Self { out, inn, weight }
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
