//! Traversal: walks along the edges — breadth-first depths from a source (`depths`, Graphalytics' BFS), depth-first
//! back-edges (`back_edges`), and transitive reach over the condensation (`reach`).

use fixedbitset::FixedBitSet;

use crate::algo::{Components, Digraph};

/// Where a node stands in a depth-first search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    New,
    Open,
    Done,
}

/// The edges that close a loop on one iterative depth-first search, sorted: it starts at the nodes with no incoming
/// edge, ascending, then at any node still unvisited, ascending, and takes successors ascending. Without them the
/// graph is acyclic. O(V + E).
#[must_use]
pub fn back_edges(graph: &Digraph) -> Vec<(usize, usize)> {
    let n = graph.out.len();
    let mut mark = vec![Mark::New; n];
    let mut back = Vec::new();
    for start in (0..n).filter(|&v| graph.inn[v].is_empty()).chain(0..n) {
        if mark[start] != Mark::New {
            continue;
        }
        mark[start] = Mark::Open;
        let mut stack = vec![(start, 0)];
        while let Some(top) = stack.last_mut() {
            let (v, next) = *top;
            let Some(&w) = graph.out[v].get(next) else {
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

/// The hops from `source` to every node along the edges, breadth first; `None` where it cannot be reached. O(V + E).
#[must_use]
pub fn depths(graph: &Digraph, source: usize) -> Vec<Option<usize>> {
    let mut depth = vec![None; graph.out.len()];
    depth[source] = Some(0);
    let mut frontier = vec![source];
    let mut hops = 0;
    while !frontier.is_empty() {
        hops += 1;
        frontier = frontier
            .iter()
            .flat_map(|&v| graph.out[v].iter().copied())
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

/// The nodes that lean on each node, directly or through others, itself excluded: ancestor sets over the
/// condensation `components` of `graph`, as bitsets. O(C·V/64 + E).
#[must_use]
pub fn reach(graph: &Digraph, components: &Components) -> Vec<usize> {
    let n = components.of.len();
    let mut ancestors: Vec<FixedBitSet> = vec![FixedBitSet::with_capacity(n); components.members.len()];
    (0..components.members.len()).rev().for_each(|g| {
        let mut set = FixedBitSet::with_capacity(n);
        components.members[g]
            .iter()
            .flat_map(|&v| graph.inn[v].iter())
            .map(|&a| components.of[a])
            .filter(|&h| h != g)
            .for_each(|h| {
                set.union_with(&ancestors[h]);
                components.members[h].iter().for_each(|&m| set.insert(m));
            });
        ancestors[g] = set;
    });
    (0..n)
        .map(|v| ancestors[components.of[v]].count_ones(..) + components.members[components.of[v]].len() - 1)
        .collect()
}
