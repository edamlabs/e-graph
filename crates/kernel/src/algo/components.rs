//! Strongly connected components and the cycles among them.

use petgraph::algo::tarjan_scc;
use petgraph::graph::{DiGraph, NodeIndex};

use crate::algo::Digraph;

/// The strongly connected components of a [`Digraph`], in Tarjan's reverse topological order.
#[derive(Debug, Clone)]
pub struct Components {
    /// The component each node belongs to.
    pub of: Vec<usize>,
    /// The nodes of each component, ascending.
    pub members: Vec<Vec<usize>>,
}

impl Digraph {
    /// The strongly connected components, in Tarjan's reverse topological order: a component's targets come before it.
    #[must_use]
    pub fn components(&self) -> Components {
        let n = self.out.len();
        let mut graph: DiGraph<(), ()> = DiGraph::with_capacity(n, 0);
        (0..n).for_each(|_| {
            graph.add_node(());
        });
        for (a, targets) in self.out.iter().enumerate() {
            for &b in targets {
                graph.add_edge(NodeIndex::new(a), NodeIndex::new(b), ());
            }
        }
        let members: Vec<Vec<usize>> = tarjan_scc(&graph)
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
