//! Components: strongly connected (`scc`) and the cycles among them, weakly connected (`wcc`).

use petgraph::algo::tarjan_scc;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::unionfind::UnionFind;

use crate::algo::Digraph;

/// The strongly connected components of a [`Digraph`], in Tarjan's reverse topological order.
#[derive(Debug, Clone)]
pub struct Components {
    /// The component each node belongs to.
    pub of: Vec<usize>,
    /// The nodes of each component, ascending.
    pub members: Vec<Vec<usize>>,
}

/// The strongly connected components, in Tarjan's reverse topological order: a component's targets come before it.
#[must_use]
pub fn scc(graph: &Digraph) -> Components {
    let n = graph.out.len();
    let mut digraph: DiGraph<(), ()> = DiGraph::with_capacity(n, 0);
    (0..n).for_each(|_| {
        digraph.add_node(());
    });
    for (a, targets) in graph.out.iter().enumerate() {
        for &b in targets {
            digraph.add_edge(NodeIndex::new(a), NodeIndex::new(b), ());
        }
    }
    let members: Vec<Vec<usize>> = tarjan_scc(&digraph)
        .into_iter()
        .map(|group| {
            let mut ids: Vec<usize> = group.into_iter().map(NodeIndex::index).collect();
            ids.sort_unstable();
            ids
        })
        .collect();
    let mut of = vec![0; n];
    members
        .iter()
        .enumerate()
        .for_each(|(g, ids)| ids.iter().for_each(|&v| of[v] = g));
    Components { of, members }
}

/// The weakly connected components, as LDBC Graphalytics labels them: each node gets the smallest node of the
/// component it reaches walking edges either way. Union-find (petgraph): O((V + E) α(V)).
#[must_use]
pub fn wcc(graph: &Digraph) -> Vec<usize> {
    let n = graph.out.len();
    let mut sets: UnionFind<usize> = UnionFind::new(n);
    for (a, targets) in graph.out.iter().enumerate() {
        for &b in targets {
            sets.union(a, b);
        }
    }
    let mut smallest = vec![usize::MAX; n];
    for v in 0..n {
        let root = sets.find_mut(v);
        smallest[root] = smallest[root].min(v);
    }
    (0..n).map(|v| smallest[sets.find_mut(v)]).collect()
}

impl Components {
    /// The components of more than one node, each ascending, ordered by their first node.
    #[must_use]
    pub fn cycles(&self) -> Vec<Vec<usize>> {
        let mut found: Vec<Vec<usize>> = self.members.iter().filter(|nodes| nodes.len() > 1).cloned().collect();
        found.sort_unstable();
        found
    }
}
