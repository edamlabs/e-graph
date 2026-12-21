//! How many nodes of each label and edges of each type a typed store holds: what an import is checked against.
//!
//! The names are the store's (`PascalCase` labels, `UPPER_SNAKE` types), so a count of the document and a count
//! of the engine are the same map or the import is wrong. At millions of rows this is the check that is affordable;
//! the full read-back stays for the small graphs.

use std::collections::{BTreeMap, HashMap};

use egraph_core::model::graph::Graph;
use egraph_naming::Ident;

use crate::error::{Error, Result};
use crate::mapping::Mapping;

/// Counts by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub nodes: BTreeMap<Ident, u64>,
    pub edges: BTreeMap<Ident, u64>,
}

fn tally<'a>(labels: impl Iterator<Item = &'a str>) -> HashMap<&'a str, u64> {
    labels.fold(HashMap::new(), |mut counts, label| {
        *counts.entry(label).or_default() += 1;
        counts
    })
}

impl Counts {
    /// What the document holds, by the names the mapping gives its labels and types.
    ///
    /// # Errors
    /// The mapping is flat, or a label has no name or shares it.
    pub fn of(mapping: &Mapping, graph: &Graph) -> Result<Self> {
        let names = mapping.names(graph)?;
        Ok(Self {
            nodes: tally(graph.nodes.iter().map(|node| node.label.as_str()))
                .into_iter()
                .map(|(label, count)| {
                    names
                        .node(label)
                        .map(|ident| (ident.clone(), count))
                        .ok_or_else(|| Error::Dangling(label.to_owned()))
                })
                .collect::<Result<_>>()?,
            edges: tally(graph.edges.iter().map(|edge| edge.label.as_str()))
                .into_iter()
                .map(|(label, count)| {
                    names
                        .edge(label)
                        .map(|ident| (ident.clone(), count))
                        .ok_or_else(|| Error::Dangling(label.to_owned()))
                })
                .collect::<Result<_>>()?,
        })
    }
}
