//! `relabel/0.1`: the label of a node or an edge, renamed by a declared map, before any driver, SDK or viewer sees it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::graph::Graph;

/// The schema tag of a relabel document.
pub const SCHEMA: &str = "relabel/0.1";

/// Old label to new label; a label the map does not name stays as it is.
pub type Names = BTreeMap<String, String>;

/// What to rename: node labels and edge labels. Two old labels may name one new.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Relabel {
    pub schema: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nodes: Names,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub edges: Names,
}

/// Keys of the map no label of the graph carried, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unused {
    pub nodes: Vec<String>,
    pub edges: Vec<String>,
}

/// The graph renamed, and the keys that matched nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Relabeled {
    pub graph: Graph,
    pub unused: Unused,
}
