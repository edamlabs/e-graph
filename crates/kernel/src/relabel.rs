//! Renaming the labels of a graph by a `relabel/0.1` map. Ids, endpoints and everything else are left as they are.

use std::collections::BTreeSet;

use crate::error::{Code, Error};
use crate::model::relabel::{self, Names, Relabel, Relabeled, Unused};

/// Relabeling of a graph.
pub(crate) struct Relabeling;

impl Relabeling {
    fn run_schema(rules: &Relabel) -> Result<(), Error> {
        (rules.schema == relabel::SCHEMA).then_some(()).ok_or_else(|| {
            Error::new(
                Code::UnsupportedSchema,
                format!("schema `{}`, expected `{}`", rules.schema, relabel::SCHEMA),
            )
        })
    }

    fn run_targets(kind: &str, names: &Names) -> Result<(), Error> {
        names
            .iter()
            .find(|(_, target)| target.is_empty())
            .map_or(Ok(()), |(old, _)| {
                Err(Error::new(
                    Code::EmptyLabel,
                    format!("{kind} label `{old}` is renamed to nothing"),
                ))
            })
    }

    /// The keys of `names` that no label in `seen` carries; `BTreeMap` order keeps them sorted.
    fn run_unused(names: &Names, seen: &BTreeSet<&str>) -> Vec<String> {
        names
            .keys()
            .filter(|key| !seen.contains(key.as_str()))
            .cloned()
            .collect()
    }

    fn run_rename(label: &mut String, names: &Names) {
        if let Some(target) = names.get(label.as_str()) {
            target.clone_into(label);
        }
    }

    /// The graph with its labels renamed, or the first refusal; the keys that matched nothing come back with it.
    pub fn run(mut graph: crate::model::graph::Graph, rules: &Relabel) -> Result<Relabeled, Error> {
        Self::run_schema(rules)?;
        Self::run_targets("node", &rules.nodes)?;
        Self::run_targets("edge", &rules.edges)?;
        let unused = Unused {
            nodes: Self::run_unused(&rules.nodes, &graph.nodes.iter().map(|n| n.label.as_str()).collect()),
            edges: Self::run_unused(&rules.edges, &graph.edges.iter().map(|e| e.label.as_str()).collect()),
        };
        graph
            .nodes
            .iter_mut()
            .for_each(|n| Self::run_rename(&mut n.label, &rules.nodes));
        graph
            .edges
            .iter_mut()
            .for_each(|e| Self::run_rename(&mut e.label, &rules.edges));
        Ok(Relabeled { graph, unused })
    }
}

#[cfg(test)]
mod tests;
