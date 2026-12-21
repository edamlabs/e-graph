//! Clustering: how close each node's neighbourhood is to a clique (`lcc`, Graphalytics' definition).

use crate::algo::Digraph;

/// How many of `sorted` are in `other`, both ascending: one merge pass.
fn common(sorted: &[usize], other: &[usize]) -> usize {
    let (mut i, mut j, mut found) = (0, 0, 0);
    while i < sorted.len() && j < other.len() {
        match sorted[i].cmp(&other[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                found += 1;
                i += 1;
                j += 1;
            }
        }
    }
    found
}

/// The local clustering coefficient, as LDBC Graphalytics defines it: a node's neighbourhood is every node linked to
/// it either way, each once, itself excluded; the coefficient is the number of edges, by direction, between two of
/// its neighbours over `k(k - 1)`, and 0 when it has fewer than two. `O(Σ_v Σ_{u ∈ N(v)} (d(u) + d(v)))`.
#[must_use]
pub fn lcc(graph: &Digraph) -> Vec<f64> {
    let n = graph.out.len();
    (0..n)
        .map(|v| {
            let mut around: Vec<usize> = graph.inn[v]
                .iter()
                .chain(&graph.out[v])
                .copied()
                .filter(|&u| u != v)
                .collect();
            around.sort_unstable();
            around.dedup();
            let k = around.len();
            if k < 2 {
                return 0.0;
            }
            let links: usize = around.iter().map(|&u| common(&graph.out[u], &around)).sum();
            #[expect(
                clippy::cast_precision_loss,
                reason = "counts above 2^53 are not a graph anyone loads"
            )]
            let coefficient = links as f64 / (k * (k - 1)) as f64;
            coefficient
        })
        .collect()
}
