//! Edges lifted to units and summed into links; ordering links aggregated into the container graph.

use std::collections::{BTreeMap, HashSet};

use crate::catalog::Catalog;
use crate::model::graph::Graph;
use crate::tree::Tree;

/// An ordering edge lifted to containers: its weight and the unit link behind it.
struct Relation {
    ends: (usize, usize),
    weight: f64,
    link: (usize, usize),
}

/// Unit links and the weighted container graph they induce.
#[derive(Debug)]
pub(crate) struct Lift {
    /// `((from unit, to unit, label), weight)`, one per distinct key, in contract order.
    pub links: Vec<((usize, usize, String), f64)>,
    /// `(from container, to container) → weight` over distinct containers, ordering labels only.
    pub edges: BTreeMap<(usize, usize), f64>,
    /// First unit link, in contract order, behind each container edge: the canonical tie-break between edges.
    pub first: BTreeMap<(usize, usize), (usize, usize)>,
    /// Weight of ordering relations that stay inside one container.
    pub inside: f64,
    /// Weight of links whose label does not order: the fourth term of the split.
    pub other: f64,
}

impl Lift {
    /// Lift every edge; `relations` names the ordering labels, `None` takes them all.
    pub fn build(graph: &Graph, tree: &Tree, catalog: &Catalog, relations: Option<&[String]>) -> Self {
        let ordering: Option<HashSet<&str>> = relations.map(|labels| labels.iter().map(String::as_str).collect());
        let orders = |label: &str| ordering.as_ref().is_none_or(|set| set.contains(label));
        let mut raw: Vec<(usize, usize, &str, f64)> = Vec::new();
        let mut ordered: Vec<Relation> = Vec::new();
        let (mut inside, mut other) = (0.0, 0.0);
        graph.edges.iter().zip(&tree.ends).for_each(|(edge, &(from, to))| {
            let unit = catalog.unit[from].zip(catalog.unit[to]);
            // ### An edge inside one aggregate is no link, so the stats leave it out too: their split sums the links.
            let folded = unit.is_some_and(|(a, b)| from != to && a == b && catalog.aggregate[a].is_some());
            if let Some((a, b)) = unit.filter(|_| !folded) {
                raw.push((a, b, edge.label.as_str(), edge.weight));
            }
            // ### The split sums the links, so only an edge that became a link is counted: one with a container end is not.
            match (unit.filter(|_| !folded), orders(&edge.label)) {
                (None, _) => {}
                (Some(_), false) => other += edge.weight,
                (Some(link), true) => match (catalog.container[from], catalog.container[to]) {
                    (Some(a), Some(b)) if a == b => inside += edge.weight,
                    (Some(a), Some(b)) => ordered.push(Relation {
                        ends: (a, b),
                        weight: edge.weight,
                        link,
                    }),
                    _ => {}
                },
            }
        });
        // ### Stable sort, then runs summed in edge order: the sums a map per key gave, in O(E log E).
        raw.sort_by(|x, y| (x.0, x.1, x.2).cmp(&(y.0, y.1, y.2)));
        let links: Vec<_> = raw
            .chunk_by(|x, y| (x.0, x.1, x.2) == (y.0, y.1, y.2))
            .map(|run| {
                let weight = run.iter().fold(0.0, |sum, r| sum + r.3);
                ((run[0].0, run[0].1, run[0].2.to_owned()), weight)
            })
            .collect();
        ordered.sort_by_key(|r| r.ends);
        let (mut edges, mut first) = (Vec::new(), Vec::new());
        ordered.chunk_by(|x, y| x.ends == y.ends).for_each(|run| {
            edges.push((run[0].ends, run.iter().fold(0.0, |sum, r| sum + r.weight)));
            first.push((run[0].ends, run.iter().map(|r| r.link).min().unwrap_or_default()));
        });
        let (edges, first) = (edges.into_iter().collect(), first.into_iter().collect());
        Self {
            links,
            edges,
            first,
            inside,
            other,
        }
    }
}

#[cfg(test)]
mod tests;
