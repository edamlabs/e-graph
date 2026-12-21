//! What a node and its subtree weigh, known before anything runs: a callers' way to size batches and choose inline or
//! async. Built once in O(n) from the containment; each ask costs O(levels · log n), never a walk of the subtree.

use serde::Serialize;
use serde_json::Value;

use crate::model::graph::Node;
use crate::tree::Tree;

const SOURCE_RANGE: &str = "range";
const RANGE_START: &str = "start";
const RANGE_END: &str = "end";

/// A node and the subtree under it, weighed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Load {
    /// The node and everything under it.
    pub nodes: usize,
    /// Nodes per level: level 0 is the node, level `k` its descendants `k` containments down.
    pub levels: Vec<usize>,
    /// Sum of the bytes the locators of those nodes span: `range.end - range.start` where the node has a range. A node
    /// that is a whole file (a `uri` and no range) counts nothing: its size is the content crate's business, and a
    /// file's functions would count again the bytes the file already holds.
    pub bytes: u64,
}

/// One depth of the forest: the preorder numbers of its nodes, ascending, and the running total of their bytes.
#[derive(Debug)]
struct Level {
    order: Vec<usize>,
    /// `bytes[k]` is the bytes of the first `k` nodes of the level.
    bytes: Vec<u64>,
}

/// The preorder interval of every node and the nodes of each depth by preorder: a subtree is one slice per level.
#[derive(Debug)]
pub(crate) struct Weights {
    first: Vec<usize>,
    end: Vec<usize>,
    depth: Vec<usize>,
    levels: Vec<Level>,
}

impl Weights {
    fn build_span(source: Option<&Value>) -> u64 {
        source
            .and_then(|s| s.get(SOURCE_RANGE))
            .and_then(|range| Some((range.get(RANGE_START)?.as_u64()?, range.get(RANGE_END)?.as_u64()?)))
            .map_or(0, |(start, end)| end.saturating_sub(start))
    }

    /// Weigh every node of the validated forest.
    pub fn build(tree: &Tree<'_>, nodes: &[Node], start: &[usize], below: &[usize]) -> Self {
        let n = nodes.len();
        let mut first = vec![0; n];
        let mut visited = Vec::with_capacity(n);
        let mut stack: Vec<usize> = (0..n).rev().filter(|&i| tree.parent[i].is_none()).collect();
        while let Some(at) = stack.pop() {
            first[at] = visited.len();
            visited.push(at);
            stack.extend(below[start[at]..start[at + 1]].iter().rev());
        }
        let mut size = vec![1_usize; n];
        visited
            .iter()
            .rev()
            .for_each(|&at| tree.parent[at].iter().for_each(|&p| size[p] += size[at]));
        // ### `tree.depth` counts containers only; a level here is one containment step, whatever the roles.
        let mut depth = vec![0_usize; n];
        let mut levels: Vec<Level> = Vec::new();
        visited.iter().enumerate().for_each(|(order, &at)| {
            depth[at] = tree.parent[at].map_or(0, |p| depth[p] + 1);
            let level_at = depth[at];
            levels.resize_with(levels.len().max(level_at + 1), || Level {
                order: Vec::new(),
                bytes: vec![0],
            });
            let level = &mut levels[level_at];
            level.order.push(order);
            level
                .bytes
                .push(level.bytes.last().copied().unwrap_or(0) + Self::build_span(nodes[at].source.as_ref()));
        });
        Self {
            end: (0..n).map(|i| first[i] + size[i]).collect(),
            first,
            depth,
            levels,
        }
    }

    /// The weight of node `at` and everything under it.
    pub fn at(&self, at: usize) -> Load {
        let (from, to) = (self.first[at], self.end[at]);
        let counted: Vec<(usize, u64)> = self.levels[self.depth[at]..]
            .iter()
            .map(|level| {
                let (lo, hi) = (
                    level.order.partition_point(|&o| o < from),
                    level.order.partition_point(|&o| o < to),
                );
                (hi - lo, level.bytes[hi] - level.bytes[lo])
            })
            .take_while(|&(count, _)| count > 0)
            .collect();
        Load {
            nodes: to - from,
            bytes: counted.iter().map(|&(_, bytes)| bytes).sum(),
            levels: counted.iter().map(|&(count, _)| count).collect(),
        }
    }

    /// The weight of the node alone.
    pub fn alone(node: &Node) -> Load {
        Load {
            nodes: 1,
            levels: vec![1],
            bytes: Self::build_span(node.source.as_ref()),
        }
    }
}

#[cfg(test)]
mod tests;
