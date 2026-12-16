//! Edges lifted to units and summed into links; ordering links aggregated into the container graph.

use std::collections::{BTreeMap, HashSet};

use crate::catalog::Catalog;
use crate::model::graph::Graph;
use crate::tree::Tree;

/// Unit links and the weighted container graph they induce.
#[derive(Debug)]
pub(crate) struct Lift {
    /// `(from unit, to unit, label) → weight`, in contract order.
    pub links: BTreeMap<(usize, usize, String), f64>,
    /// `(from container, to container) → weight` over distinct containers, ordering labels only.
    pub edges: BTreeMap<(usize, usize), f64>,
    /// First unit link, in contract order, behind each container edge: the canonical tie-break between edges.
    pub first: BTreeMap<(usize, usize), (usize, usize)>,
    /// Weight of ordering relations that stay inside one container.
    pub inside: f64,
}

impl Lift {
    /// Lift every edge; `relations` names the ordering labels, `None` takes them all.
    pub fn build(graph: &Graph, tree: &Tree, catalog: &Catalog, relations: Option<&[String]>) -> Self {
        let ordering: Option<HashSet<&str>> = relations.map(|labels| labels.iter().map(String::as_str).collect());
        let orders = |label: &str| ordering.as_ref().is_none_or(|set| set.contains(label));
        let mut links: BTreeMap<(usize, usize, String), f64> = BTreeMap::new();
        let mut edges: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        let mut first: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        let mut inside = 0.0;
        graph.edges.iter().for_each(|edge| {
            let (from, to) = (tree.index[&edge.from], tree.index[&edge.to]);
            if let (Some(a), Some(b)) = (catalog.unit[from], catalog.unit[to]) {
                *links.entry((a, b, edge.label.clone())).or_insert(0.0) += edge.weight;
            }
            match (orders(&edge.label), catalog.container[from], catalog.container[to]) {
                (true, Some(a), Some(b)) if a == b => inside += edge.weight,
                (true, Some(a), Some(b)) => {
                    *edges.entry((a, b)).or_insert(0.0) += edge.weight;
                    let link = catalog.unit[from]
                        .zip(catalog.unit[to])
                        .unwrap_or((usize::MAX, usize::MAX));
                    first
                        .entry((a, b))
                        .and_modify(|seen| *seen = (*seen).min(link))
                        .or_insert(link);
                }
                _ => {}
            }
        });
        Self {
            links,
            edges,
            first,
            inside,
        }
    }
}
