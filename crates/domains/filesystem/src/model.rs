//! A walked tree as the graph the core reads: every directory a container under its parent, every file a unit.

use std::collections::BTreeMap;

use kernel::model::annotation::{Annotations, Namespace, Values};
use kernel::model::graph::{self, Graph, Node};
use serde_json::json;

use crate::bank;
use crate::facts::{Content, Count, Facts};

/// One file of the tree: its path from the root, the digest of its bytes and its facts.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub hash: String,
    pub facts: Facts,
}

/// A walked tree: its title, every directory entered (`""` the root), every file read, and how tokens were counted.
#[derive(Debug, Clone)]
pub struct Tree {
    pub title: String,
    pub dirs: Vec<String>,
    pub files: Vec<Entry>,
    pub count: Count,
}

impl Tree {
    fn graph_id(prefix: &str, path: &str) -> String {
        let escaped = bank::ESCAPES
            .iter()
            .fold(path.to_owned(), |text, (from, to)| text.replace(from, to));
        format!("{prefix}{escaped}")
    }

    fn graph_parent(path: &str) -> String {
        Self::graph_id(bank::DIRECTORY_ID, path.rsplit_once('/').map_or("", |(dir, _)| dir))
    }

    fn graph_name(path: &str) -> &str {
        path.rsplit_once('/').map_or(path, |(_, name)| name)
    }

    fn graph_directory(&self, path: &str) -> Node {
        Node {
            id: Self::graph_id(bank::DIRECTORY_ID, path),
            label: bank::DIRECTORY.to_owned(),
            name: if path.is_empty() {
                self.title.clone()
            } else {
                Self::graph_name(path).to_owned()
            },
            parent: (!path.is_empty()).then(|| Self::graph_parent(path)),
            metrics: BTreeMap::new(),
            props: path.is_empty().then(|| json!({ bank::COUNT: self.count.word() })),
            source: None,
            traits: Values::new(),
        }
    }

    fn graph_file(entry: &Entry) -> Node {
        let facts = &entry.facts;
        let (metrics, words) = match &facts.content {
            Content::Text {
                lines,
                tokens,
                language,
            } => (
                vec![
                    (bank::BYTES, facts.bytes),
                    (bank::LINES, *lines),
                    (bank::TOKENS, *tokens),
                ],
                vec![(bank::KIND, Some(bank::TEXT)), (bank::LANGUAGE, language.as_deref())],
            ),
            Content::Binary => (vec![(bank::BYTES, facts.bytes)], vec![(bank::KIND, Some(bank::BINARY))]),
        };
        Node {
            id: Self::graph_id(bank::FILE_ID, &entry.path),
            label: bank::FILE.to_owned(),
            name: Self::graph_name(&entry.path).to_owned(),
            parent: Some(Self::graph_parent(&entry.path)),
            #[expect(clippy::cast_precision_loss, reason = "a metric is an f64 in the contract")]
            metrics: metrics.into_iter().map(|(key, n)| (key.to_owned(), n as f64)).collect(),
            props: None,
            source: Some(json!({ bank::URI: entry.path, bank::HASH: entry.hash })),
            traits: words
                .into_iter()
                .chain([(bank::FORMAT, facts.format.as_deref())])
                .filter_map(|(key, word)| Some((key.to_owned(), json!(word?))))
                .collect(),
        }
    }

    /// The domain's intrinsics declaration.
    #[must_use]
    pub fn declaration() -> Namespace {
        Namespace {
            name: bank::NAME.to_owned(),
            version: bank::VERSION.to_owned(),
            provenance: bank::PROVENANCE.to_owned(),
            rollup: bank::ROLLUP.iter().map(|&(key, how)| (key.to_owned(), how)).collect(),
            schema: None,
        }
    }

    /// The tree as graph/0.1: directories in the order walked, then files; no edges.
    #[must_use]
    pub fn graph(&self) -> Graph {
        Graph {
            schema: graph::SCHEMA.to_owned(),
            domain: Some(bank::NAME.to_owned()),
            title: Some(self.title.clone()),
            nodes: self
                .dirs
                .iter()
                .map(|dir| self.graph_directory(dir))
                .chain(self.files.iter().map(Self::graph_file))
                .collect(),
            edges: Vec::new(),
            signals: Vec::new(),
            intrinsics: Some(Self::declaration()),
            namespaces: Vec::new(),
            annotations: Annotations::default(),
            annotation_errors: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
