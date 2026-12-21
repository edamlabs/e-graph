//! `communities`: associated containers drawn by their groups (spec 04 §4d). Direction is ignored: Louvain finds the
//! groups, a maximum spanning forest that spans each group before it bridges two draws the tree, and `PageRank` picks
//! each tree's root.

use std::collections::{BTreeMap, VecDeque};

use petgraph::unionfind::UnionFind;

use crate::algo::Digraph;
use crate::algo::centrality::pagerank;
use crate::algo::community::louvain;
use crate::strategy::{Ground, Shape, Strategy};

/// `PageRank` damping, as Graphalytics fixes it.
const DAMPING: f64 = 0.85;

/// `PageRank` rounds, as Graphalytics fixes them.
const ROUNDS: u32 = 20;

/// Groups associated containers and hangs each spanning tree from its most central container.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Communities<'v> {
    /// The labels that associate containers.
    pub relations: &'v [String],
}

impl Communities<'_> {
    /// Each unordered pair `(a, b)`, `a < b`, with the weight of its relations either way summed.
    fn pairs(ground: &Ground<'_>) -> BTreeMap<(usize, usize), f64> {
        let mut pairs: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        ground
            .edges
            .iter()
            .filter(|&(&(a, b), _)| a != b)
            .for_each(|(&(a, b), &w)| *pairs.entry((a.min(b), a.max(b))).or_default() += w);
        pairs
    }

    /// Kruskal over the pairs: inside one community first, then heavier, then smaller `(a, b)`. Each container's
    /// neighbours along the forest, ascending.
    fn forest(n: usize, pairs: &BTreeMap<(usize, usize), f64>, community: &[usize]) -> Vec<Vec<usize>> {
        let mut order: Vec<(&(usize, usize), &f64)> = pairs.iter().filter(|&(_, &w)| w > 0.0).collect();
        order.sort_by(|(x, wx), (y, wy)| {
            let across = |&(a, b): &(usize, usize)| community[a] != community[b];
            across(x).cmp(&across(y)).then(wy.total_cmp(wx)).then(x.cmp(y))
        });
        let mut sets: UnionFind<usize> = UnionFind::new(n);
        let mut tree: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (&(a, b), _) in order.into_iter().filter(|&(&(a, b), _)| sets.union(a, b)) {
            tree[a].push(b);
            tree[b].push(a);
        }
        for neighbours in &mut tree {
            neighbours.sort_unstable();
        }
        tree
    }
}

impl Strategy for Communities<'_> {
    fn run(&self, ground: &Ground<'_>) -> Shape {
        let n = ground.names.len();
        let pairs = Self::pairs(ground);
        let community = louvain(&Digraph::weighted(
            n,
            ground.edges.iter().map(|(&(a, b), &w)| (a, b, w)),
        ));
        let score = pagerank(
            &Digraph::new(n, pairs.keys().flat_map(|&(a, b)| [(a, b), (b, a)])),
            DAMPING,
            ROUNDS,
        );
        let tree = Self::forest(n, &pairs, &community);
        let central = |a: &usize, b: &usize| {
            score[*a]
                .total_cmp(&score[*b])
                .then(ground.sizes[*a].total_cmp(&ground.sizes[*b]))
                .then(b.cmp(a))
        };
        let mut by_score: Vec<usize> = (0..n).collect();
        by_score.sort_by(|a, b| central(b, a));
        let (mut parent, mut root, mut rank) = (vec![None; n], vec![usize::MAX; n], vec![0; n]);
        let mut visit: Vec<usize> = Vec::with_capacity(n);
        for &top in &by_score {
            if root[top] != usize::MAX {
                continue;
            }
            root[top] = top;
            let mut queue = VecDeque::from([top]);
            while let Some(v) = queue.pop_front() {
                visit.push(v);
                let above = parent[v];
                for &u in tree[v].iter().filter(|&&u| Some(u) != above) {
                    (parent[u], root[u], rank[u]) = (Some(v), top, rank[v] + 1);
                    queue.push_back(u);
                }
            }
        }
        let mut reach = vec![0; n];
        for &v in visit.iter().rev() {
            if let Some(p) = parent[v] {
                reach[p] += reach[v] + 1;
            }
        }
        let mut degree = vec![0; n];
        for &(a, b) in pairs.keys() {
            degree[a] += 1;
            degree[b] += 1;
        }
        let branched = |a: usize, b: usize| parent[a] == Some(b) || parent[b] == Some(a);
        Shape {
            layer: rank.clone(),
            rank,
            in_cycle: vec![false; n],
            component: community,
            trunk: by_score.first().copied(),
            reach,
            fan_in: degree.clone(),
            fan_out: degree,
            branch_weight: (0..n)
                .map(|i| parent[i].map_or(0.0, |p| pairs[&(i.min(p), i.max(p))]))
                .collect(),
            threads: ground
                .edges
                .iter()
                .filter(|&(&(a, b), _)| !branched(a, b))
                .map(|(&(a, b), &w)| (a, b, w))
                .collect(),
            score: Some(score),
            tree_parent: parent,
            root,
        }
    }

    fn relations(&self) -> Option<&[String]> {
        Some(self.relations)
    }
}

#[cfg(test)]
mod tests;
