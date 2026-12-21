//! Community: groups of densely linked nodes (`cdlp`, Graphalytics' label propagation).

use crate::algo::Digraph;

/// Community detection by label propagation for exactly `iterations` rounds, as LDBC Graphalytics defines it: every
/// node starts with its own index as label; each round, synchronously, a node takes the label most frequent among its
/// sources and its targets — a node that is both counts twice — the smallest on a tie; a node with no neighbour keeps
/// its label. O(iterations · (V + E log E)).
#[must_use]
pub fn cdlp(graph: &Digraph, iterations: u32) -> Vec<usize> {
    let n = graph.out.len();
    let mut label: Vec<usize> = (0..n).collect();
    for _ in 0..iterations {
        label = (0..n)
            .map(|v| {
                let mut seen: Vec<usize> = graph.inn[v].iter().chain(&graph.out[v]).map(|&u| label[u]).collect();
                seen.sort_unstable();
                seen.chunk_by(|a, b| a == b)
                    .map(|run| (run.len(), run[0]))
                    .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
                    .map_or(label[v], |(_, l)| l)
            })
            .collect();
    }
    label
}
