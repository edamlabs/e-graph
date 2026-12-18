//! The graph's shape the inputs are cut from, built once.

use std::collections::{BTreeMap, HashMap};

use egraph_core::model::annotation::{Layers, Values};
use egraph_core::model::graph::{Graph, Node};

use crate::annotator::Input;
use crate::schedule::Texts;

/// The graph's shape the inputs are cut from, built once: ids, ancestry, relations, subtrees.
pub(super) struct Index {
    pub ids: HashMap<String, usize>,
    pub uris: HashMap<String, usize>,
    parent: Vec<Option<usize>>,
    out: Vec<Vec<usize>>,
    inn: Vec<Vec<usize>>,
    pub roots: Vec<usize>,
    members: Vec<Vec<usize>>,
    children: Vec<Vec<usize>>,
    /// Nodes by containment depth, the deepest level first; a node under or in a containment cycle is a root.
    pub levels: Vec<Vec<usize>>,
}

impl Index {
    pub fn of(graph: &Graph) -> Self {
        let ids: HashMap<String, usize> = graph.nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect();
        let mut uris = HashMap::new();
        graph.nodes.iter().enumerate().for_each(|(i, node)| {
            let source = node.source.as_ref();
            let uri = source.and_then(|s| s.get("uri")?.as_str());
            let ranged = source.is_some_and(|s| s.get("range").is_some());
            uri.filter(|_| !ranged).into_iter().for_each(|uri| {
                uris.entry(uri.to_owned()).or_insert(i);
            });
        });
        let parent: Vec<Option<usize>> = graph
            .nodes
            .iter()
            .map(|n| n.parent.as_deref().and_then(|p| ids.get(p).copied()))
            .collect();
        let mut out = vec![Vec::new(); graph.nodes.len()];
        let mut inn = vec![Vec::new(); graph.nodes.len()];
        graph.edges.iter().enumerate().for_each(|(e, edge)| {
            let ends = (ids.get(&edge.from), ids.get(&edge.to));
            ends.0.into_iter().for_each(|&f| out[f].push(e));
            ends.1.into_iter().for_each(|&t| inn[t].push(e));
        });
        let part_of: Vec<usize> = (0..graph.nodes.len()).map(|i| Self::of_root(&parent, i)).collect();
        let roots: Vec<usize> = (0..graph.nodes.len()).filter(|&i| part_of[i] == i).collect();
        let slot: HashMap<usize, usize> = roots.iter().enumerate().map(|(s, &r)| (r, s)).collect();
        let mut members = vec![Vec::new(); roots.len()];
        part_of
            .iter()
            .enumerate()
            .for_each(|(i, root)| members[slot[root]].push(i));
        let depths: Vec<Option<usize>> = (0..graph.nodes.len()).map(|i| Self::of_depth(&parent, i)).collect();
        let mut children = vec![Vec::new(); graph.nodes.len()];
        depths
            .iter()
            .enumerate()
            .filter(|(_, depth)| depth.is_some_and(|d| d > 0))
            .for_each(|(i, _)| children[parent[i].unwrap_or(i)].push(i));
        let deepest = depths.iter().flatten().copied().max().unwrap_or(0);
        let mut levels = vec![Vec::new(); deepest + 1];
        depths
            .iter()
            .enumerate()
            .for_each(|(i, depth)| levels[deepest - depth.unwrap_or(0)].push(i));
        Self {
            ids,
            uris,
            parent,
            out,
            inn,
            roots,
            members,
            children,
            levels,
        }
    }

    /// How many containers lie above `node`; none when the walk never ends (a cycle above or at it).
    fn of_depth(parent: &[Option<usize>], node: usize) -> Option<usize> {
        let walked = std::iter::successors(Some(node), |&at| parent[at])
            .take(parent.len() + 1)
            .count();
        (walked <= parent.len()).then_some(walked - 1)
    }

    /// The root above `node`; a node inside a containment cycle is its own root, so the walk always ends.
    fn of_root(parent: &[Option<usize>], node: usize) -> usize {
        let mut at = node;
        for _ in 0..=parent.len() {
            match parent[at] {
                Some(up) => at = up,
                None => return at,
            }
        }
        node
    }

    /// The text `node` stands for: its file whole, or the bytes its range spans; none without both ends of it.
    fn content<'t>(node: &Node, texts: &'t Texts) -> Option<&'t str> {
        let source = node.source.as_ref()?;
        let text = texts.get(source.get("uri")?.as_str()?)?;
        source.get("range").map_or(Some(text.as_str()), |range| {
            let at = |key: &str| usize::try_from(range.get(key)?.as_u64()?).ok();
            text.get(at("start")?..at("end")?)
        })
    }

    /// The input of node `at`; `below` is what a cascading annotator wrote so far, by node, or none outside a cascade.
    pub fn input_node<'g>(
        &self,
        graph: &'g Graph,
        at: usize,
        reads: &[String],
        texts: Option<&'g Texts>,
        below: Option<&'g HashMap<usize, Values>>,
    ) -> Input<'g> {
        let node = &graph.nodes[at];
        let ancestors = std::iter::successors(self.parent[at], |&up| self.parent[up].filter(|&next| next != at))
            .take(graph.nodes.len())
            .map(|up| &graph.nodes[up])
            .collect();
        Input::Node {
            node,
            ancestors,
            incoming: self.inn[at].iter().map(|&e| &graph.edges[e]).collect(),
            outgoing: self.out[at].iter().map(|&e| &graph.edges[e]).collect(),
            reads: Self::reading(graph.annotations.nodes.get(&node.id), reads),
            content: texts.and_then(|texts| Self::content(node, texts)),
            below: below.map_or_else(BTreeMap::new, |written| {
                self.children[at]
                    .iter()
                    .filter_map(|&c| written.get(&c).map(|values| (graph.nodes[c].id.as_str(), values)))
                    .collect()
            }),
        }
    }

    pub fn input_partition<'g>(&self, graph: &'g Graph, slot: usize, reads: &[String]) -> Input<'g> {
        let root = self.roots[slot];
        let nodes: Vec<&Node> = self.members[slot].iter().map(|&i| &graph.nodes[i]).collect();
        let mut touching: Vec<usize> = self.members[slot]
            .iter()
            .flat_map(|&i| self.out[i].iter().chain(&self.inn[i]).copied())
            .collect();
        touching.sort_unstable();
        touching.dedup();
        Input::Partition {
            root: &graph.nodes[root],
            edges: touching.into_iter().map(|e| &graph.edges[e]).collect(),
            reads: nodes
                .iter()
                .filter_map(|n| {
                    let seen = Self::reading(graph.annotations.nodes.get(&n.id), reads);
                    (!seen.is_empty()).then_some((n.id.as_str(), seen))
                })
                .collect(),
            nodes,
        }
    }

    /// The layers of `reads` among what a node carries.
    fn reading(layers: Option<&Layers>, reads: &[String]) -> Layers {
        layers.map_or_else(BTreeMap::new, |layers| {
            reads
                .iter()
                .filter_map(|name| layers.get(name).map(|values| (name.clone(), values.clone())))
                .collect()
        })
    }
}
