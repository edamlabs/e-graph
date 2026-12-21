//! Merging annotation documents into a graph, and the digest that says which graph a document read.
//! Both are deterministic: the merged graph is the same whatever order the documents arrive in.

use std::collections::HashSet;
use std::fmt::Write;

use serde::{Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::check::Check;
use crate::error::{Code, Error};
use crate::model::annotation::{self, Document};
use crate::model::graph::Graph;
use crate::tree::Tree;

/// The parts of a graph its annotators add; the digest is taken without them.
const ANNOTATION_KEYS: [&str; 3] = ["namespaces", "annotations", "annotationErrors"];

/// A JSON value written with its object keys sorted, whatever order it was read in.
struct Canonical<'a>(&'a Value);

impl Serialize for Canonical<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Object(map) => {
                let mut entries: Vec<_> = map.iter().collect();
                entries.sort_unstable_by_key(|(key, _)| key.as_str());
                serializer.collect_map(entries.into_iter().map(|(key, value)| (key, Canonical(value))))
            }
            Value::Array(items) => serializer.collect_seq(items.iter().map(Canonical)),
            scalar => scalar.serialize(serializer),
        }
    }
}

/// Digest and merge of annotated graphs.
pub(crate) struct Merge;

impl Merge {
    fn run_schema(document: &Document) -> Result<(), Error> {
        (document.schema == annotation::SCHEMA).then_some(()).ok_or_else(|| {
            Error::new(
                Code::UnsupportedSchema,
                format!("schema `{}`, expected `{}`", document.schema, annotation::SCHEMA),
            )
        })
    }

    fn run_digest(graph: &Graph, documents: &[&Document]) -> Result<(), Error> {
        let wanted = documents
            .iter()
            .any(|d| d.digest.is_some())
            .then(|| Self::digest(graph));
        documents
            .iter()
            .find(|d| d.digest.as_deref().is_some_and(|read| Some(read) != wanted.as_deref()))
            .map_or(Ok(()), |d| {
                Err(Error::new(
                    Code::DigestMismatch,
                    format!("the document of `{}` read another graph", d.namespace.name),
                ))
            })
    }

    /// Hex SHA-256 of the graph's canonical JSON (object keys sorted, compact) without its annotation parts.
    pub fn digest(graph: &Graph) -> String {
        let mut value = serde_json::to_value(graph).unwrap_or_default();
        if let Value::Object(map) = &mut value {
            for key in ANNOTATION_KEYS {
                map.remove(key);
            }
        }
        let bytes = serde_json::to_vec(&Canonical(&value)).unwrap_or_default();
        Sha256::digest(bytes).iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
    }

    /// The graph with every document placed under its namespace, or the first refusal.
    pub fn run(mut graph: Graph, documents: &[Document]) -> Result<Graph, Error> {
        let mut ordered: Vec<&Document> = documents.iter().collect();
        ordered.sort_by(|a, b| a.namespace.name.cmp(&b.namespace.name));
        ordered.iter().try_for_each(|d| Self::run_schema(d))?;
        let mut taken: HashSet<&str> = graph.namespaces.iter().map(|ns| ns.name.as_str()).collect();
        ordered.iter().try_for_each(|d| {
            taken.insert(d.namespace.name.as_str()).then_some(()).ok_or_else(|| {
                Error::new(
                    Code::DuplicateNamespace,
                    format!("namespace `{}` already has its writer", d.namespace.name),
                )
            })
        })?;
        Self::run_digest(&graph, &ordered)?;
        for d in &ordered {
            let name = &d.namespace.name;
            graph.namespaces.push(d.namespace.clone());
            if !d.graph.is_empty() {
                graph.annotations.graph.insert(name.clone(), d.graph.clone());
            }
            d.nodes
                .iter()
                .filter(|(_, values)| !values.is_empty())
                .for_each(|(id, values)| {
                    graph
                        .annotations
                        .nodes
                        .entry(id.clone())
                        .or_default()
                        .insert(name.clone(), values.clone());
                });
            graph.annotation_errors.extend(d.errors.iter().cloned());
        }
        graph.namespaces.sort_by(|a, b| a.name.cmp(&b.name));
        graph.annotation_errors.sort();
        Check::run(&graph, &Tree::build_index(&graph)?)?;
        Ok(graph)
    }
}

#[cfg(test)]
mod tests;
