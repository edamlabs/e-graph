//! Community: groups of densely linked nodes — `cdlp` (Graphalytics' label propagation), `louvain` (modularity
//! optimisation, Blondel et al. 2008) and the `modularity` both are judged by.

use crate::algo::Digraph;

/// A cap on the local-moving sweeps of one Louvain level: each sweep strictly raises modularity, so it is only a guard
/// against floating-point ties cycling.
const SWEEPS: usize = 100;

/// The smallest modularity a sweep must gain for a level to go on, and a level for the next one: the tolerance of
/// Neo4j GDS (`tolerance`, 1e-4), where the pass is deemed stable once the modularity moves by less.
pub const TOLERANCE: f64 = 1e-4;

/// The graph read undirected: each node's neighbours, ascending, with the summed weight of the edges joining the two
/// either way; a loop is kept as `(v, v)`.
type Weighted = Vec<Vec<(usize, f64)>>;

/// Every edge read both ways, the weights between the same two nodes summed.
fn undirected(graph: &Digraph) -> Weighted {
    let mut pairs: Vec<(usize, usize, f64)> = graph
        .out
        .iter()
        .enumerate()
        .flat_map(|(a, targets)| {
            targets
                .iter()
                .zip(&graph.weight[a])
                .flat_map(move |(&b, &w)| [(a, b, w), (b, a, w)])
        })
        .collect();
    pairs.sort_unstable_by_key(|&(a, b, _)| (a, b));
    let mut adjacency: Weighted = vec![Vec::new(); graph.out.len()];
    for run in pairs.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
        adjacency[run[0].0].push((run[0].1, run.iter().map(|&(.., w)| w).sum()));
    }
    adjacency
}

/// One Louvain level: every node, in index order, moves to the neighbouring community with the largest strict gain in
/// modularity, until a sweep moves none or gains less than `tolerance` of modularity. Returns each node's community,
/// numbered by first appearance, and the modularity the level gained.
fn level(adjacency: &Weighted, tolerance: f64) -> (Vec<usize>, f64) {
    let n = adjacency.len();
    let degree: Vec<f64> = adjacency
        .iter()
        .map(|edges| edges.iter().map(|&(_, w)| w).sum())
        .collect();
    let total: f64 = degree.iter().sum();
    let mut community: Vec<usize> = (0..n).collect();
    let mut weight_of = degree.clone();
    let mut toward = vec![0.0; n];
    let mut gained = 0.0;
    for _ in 0..SWEEPS {
        let mut sweep_gain = 0.0;
        for v in (0..n).filter(|_| total > 0.0) {
            let own = community[v];
            let mut touched: Vec<usize> = adjacency[v]
                .iter()
                .filter(|&&(u, _)| u != v)
                .map(|&(u, w)| {
                    toward[community[u]] += w;
                    community[u]
                })
                .collect();
            touched.sort_unstable();
            touched.dedup();
            weight_of[own] -= degree[v];
            let gain = |c: usize| toward[c] - weight_of[c] * degree[v] / total;
            let best = touched
                .iter()
                .copied()
                .fold(own, |best, c| if gain(c) > gain(best) { c } else { best });
            // A move's modularity change is its `gain` difference over half the total weight (the edge count).
            sweep_gain += 2.0 * (gain(best) - gain(own)) / total;
            weight_of[best] += degree[v];
            community[v] = best;
            for &c in &touched {
                toward[c] = 0.0;
            }
        }
        gained += sweep_gain;
        if sweep_gain <= tolerance {
            break;
        }
    }
    let mut number = vec![usize::MAX; n];
    let mut next = 0;
    for v in 0..n {
        if number[community[v]] == usize::MAX {
            number[community[v]] = next;
            next += 1;
        }
    }
    (community.iter().map(|&c| number[c]).collect(), gained)
}

/// The graph of communities: one node per community, the edges between two communities summed, those inside one kept
/// as its loop.
fn aggregate(adjacency: &Weighted, community: &[usize]) -> Weighted {
    let count = community.iter().max().map_or(0, |&c| c + 1);
    let mut pairs: Vec<(usize, usize, f64)> = adjacency
        .iter()
        .enumerate()
        .flat_map(|(a, edges)| edges.iter().map(move |&(b, w)| (community[a], community[b], w)))
        .collect();
    pairs.sort_unstable_by_key(|&(a, b, _)| (a, b));
    let mut graph: Weighted = vec![Vec::new(); count];
    for run in pairs.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
        graph[run[0].0].push((run[0].1, run.iter().map(|&(.., w)| w).sum()));
    }
    graph
}

/// Communities by Louvain modularity optimisation over the graph read undirected and weighted (Blondel et al. 2008): local moving
/// in node order, then each community folded into one node, level after level until nothing moves. Deterministic: no
/// seed, no threads; a tie keeps the current community, else the smallest. Each node is labelled by the smallest node
/// of its community. O(levels · sweeps · (V + E log E)). The levels and sweeps stop when one gains no more than
/// [`TOLERANCE`] of modularity.
#[must_use]
pub fn louvain(graph: &Digraph) -> Vec<usize> {
    louvain_within(graph, TOLERANCE)
}

/// [`louvain`] with the modularity a sweep and a level must gain to go on: 0 runs to the fixpoint.
#[must_use]
pub fn louvain_within(graph: &Digraph, tolerance: f64) -> Vec<usize> {
    let n = graph.out.len();
    let mut adjacency = undirected(graph);
    let mut group: Vec<usize> = (0..n).collect();
    loop {
        let (community, gained) = level(&adjacency, tolerance);
        if gained <= 0.0 {
            break;
        }
        group = group.iter().map(|&g| community[g]).collect();
        adjacency = aggregate(&adjacency, &community);
        if gained <= tolerance {
            break;
        }
    }
    let mut smallest = vec![usize::MAX; n];
    for v in 0..n {
        smallest[group[v]] = smallest[group[v]].min(v);
    }
    group.iter().map(|&g| smallest[g]).collect()
}

/// Newman's modularity of a partition over the graph read undirected: the share of edge weight inside groups minus
/// what a random graph of the same degrees would put there. 0 on a graph with no edge.
#[must_use]
pub fn modularity(graph: &Digraph, groups: &[usize]) -> f64 {
    let adjacency = undirected(graph);
    let total: f64 = adjacency.iter().flatten().map(|&(_, w)| w).sum();
    if total == 0.0 {
        return 0.0;
    }
    let count = groups.iter().max().map_or(0, |&g| g + 1);
    let (mut inside, mut weight) = (vec![0.0; count], vec![0.0; count]);
    for (a, edges) in adjacency.iter().enumerate() {
        for &(b, w) in edges {
            weight[groups[a]] += w;
            if groups[a] == groups[b] {
                inside[groups[a]] += w;
            }
        }
    }
    inside
        .iter()
        .zip(&weight)
        .map(|(&i, &k)| i / total - (k / total).powi(2))
        .sum()
}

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
