//! The graph algorithms every domain calls, over nodes numbered `0..n`: strongly connected components, the cycles
//! among them, transitive reach and degrees. A domain numbers its nodes in the order it wants results sorted by.

use fixedbitset::FixedBitSet;
use petgraph::algo::tarjan_scc;
use petgraph::graph::{DiGraph, NodeIndex};

/// A directed graph over `0..n`: each node's distinct targets and sources, ascending.
#[derive(Debug, Clone)]
pub struct Digraph {
    out: Vec<Vec<usize>>,
    inn: Vec<Vec<usize>>,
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

    /// The hops from `source` to every node along the edges, breadth first; `None` where it cannot be reached.
    #[must_use]
    pub fn depths(&self, source: usize) -> Vec<Option<usize>> {
        let mut depth = vec![None; self.out.len()];
        depth[source] = Some(0);
        let mut frontier = vec![source];
        let mut hops = 0;
        while !frontier.is_empty() {
            hops += 1;
            frontier = frontier
                .iter()
                .flat_map(|&v| self.out[v].iter().copied())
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

/// The strongly connected components of a [`Digraph`], in Tarjan's reverse topological order.
#[derive(Debug, Clone)]
pub struct Components {
    /// The component each node belongs to.
    pub of: Vec<usize>,
    /// The nodes of each component, ascending.
    pub members: Vec<Vec<usize>>,
}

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

    /// The components of more than one node, each ascending, ordered by their first node.
    #[must_use]
    pub fn cycles(&self) -> Vec<Vec<usize>> {
        let mut found: Vec<Vec<usize>> = self.members.iter().filter(|nodes| nodes.len() > 1).cloned().collect();
        found.sort_unstable();
        found
    }

    /// The nodes that lean on each node, directly or through others, itself excluded: ancestor sets over the
    /// condensation, as bitsets.
    #[must_use]
    pub fn reach(&self, graph: &Digraph) -> Vec<usize> {
        let n = self.of.len();
        let mut ancestors: Vec<FixedBitSet> = vec![FixedBitSet::with_capacity(n); self.members.len()];
        (0..self.members.len()).rev().for_each(|g| {
            let mut set = FixedBitSet::with_capacity(n);
            self.members[g]
                .iter()
                .flat_map(|&v| graph.inn[v].iter())
                .map(|&a| self.of[a])
                .filter(|&h| h != g)
                .for_each(|h| {
                    set.union_with(&ancestors[h]);
                    self.members[h].iter().for_each(|&m| set.insert(m));
                });
            ancestors[g] = set;
        });
        (0..n)
            .map(|v| ancestors[self.of[v]].count_ones(..) + self.members[self.of[v]].len() - 1)
            .collect()
    }
}
