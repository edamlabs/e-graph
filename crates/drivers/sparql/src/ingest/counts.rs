//! How many nodes of each class and pairs of each predicate a typed graph holds: what a load is checked against.
//!
//! A parallel edge is one typed triple (`<from> <TYPE> <to>` is a set), so a predicate counts distinct pairs; the edge
//! resources count edges, and the totals say they all arrived.

use std::collections::{BTreeMap, HashMap, HashSet};

use kernel::model::graph::Graph;
use port::names::{Ident, Names};

use crate::bank::Statement;
use crate::error::{Error, Result};
use crate::mapping::Mapping;
use crate::store::Triplestore;

/// Counts by name, and the totals of `eg:Node` and `eg:Edge`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub nodes: BTreeMap<Ident, u64>,
    pub edges: BTreeMap<Ident, u64>,
    pub total_nodes: u64,
    pub total_edges: u64,
}

fn count(store: &dyn Triplestore, statement: &str) -> Result<u64> {
    store
        .select(statement)?
        .first()
        .and_then(|row| row.get("count"))
        .ok_or_else(|| Error::Sparql("a count has no row".into()))?
        .parse()
        .map_err(|_| Error::Sparql("a count is not a number".into()))
}

fn named(names: &Names, label: &str, node: bool) -> Result<Ident> {
    (if node { names.node(label) } else { names.edge(label) })
        .cloned()
        .ok_or_else(|| Error::Graph(format!("`{label}` has no name")))
}

impl Counts {
    /// What the document holds, by the names the mapping gives its labels and types.
    ///
    /// # Errors
    /// A label has no name or shares one, as [`crate::ingest::rdf::encode`] would refuse.
    pub fn of(graph: &Graph) -> Result<Self> {
        let names = Names::of(graph, None)?;
        names.disjoint()?;
        let mut nodes: HashMap<&str, u64> = HashMap::new();
        graph
            .nodes
            .iter()
            .for_each(|node| *nodes.entry(node.label.as_str()).or_default() += 1);
        let mut pairs: HashMap<&str, HashSet<(&str, &str)>> = HashMap::new();
        graph.edges.iter().for_each(|edge| {
            pairs
                .entry(edge.label.as_str())
                .or_default()
                .insert((edge.from.as_str(), edge.to.as_str()));
        });
        Ok(Self {
            nodes: nodes
                .into_iter()
                .map(|(label, count)| Ok((named(&names, label, true)?, count)))
                .collect::<Result<_>>()?,
            edges: pairs
                .into_iter()
                .map(|(label, pairs)| Ok((named(&names, label, false)?, pairs.len() as u64)))
                .collect::<Result<_>>()?,
            total_nodes: graph.nodes.len() as u64,
            total_edges: graph.edges.len() as u64,
        })
    }

    /// What the store holds of the names `self` lists, in the mapping's graph.
    ///
    /// # Errors
    /// The store failed a statement.
    pub fn held(&self, store: &dyn Triplestore, mapping: &Mapping) -> Result<Self> {
        let dataset = mapping.graph()?;
        let of = |statement: Statement, ident: &Ident| {
            count(store, &statement.counted(dataset.as_deref(), &mapping.iri(ident)))
        };
        Ok(Self {
            nodes: self
                .nodes
                .keys()
                .map(|label| Ok((label.clone(), of(Statement::CountClass, label)?)))
                .collect::<Result<_>>()?,
            edges: self
                .edges
                .keys()
                .map(|kind| Ok((kind.clone(), of(Statement::CountPredicate, kind)?)))
                .collect::<Result<_>>()?,
            total_nodes: count(store, &Statement::CountNodes.render_in("", dataset.as_deref()))?,
            total_edges: count(store, &Statement::CountEdges.render_in("", dataset.as_deref()))?,
        })
    }
}

#[cfg(test)]
mod tests;
