//! `projection/0.1`: the computed structure, the renderer's only input. Internal references are array indices.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::model::annotation::{AnnotationError, Layers, Namespace, Values};
use crate::model::graph::Severity;
use crate::model::number::{Number, Slot};

/// The schema tag this core writes.
pub const SCHEMA: &str = "projection/0.1";

/// The structure, ready to draw.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Projection {
    pub schema: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub strategy: &'static str,
    pub containers: Vec<Container>,
    pub units: Vec<Unit>,
    pub elements: Vec<Element>,
    pub links: Vec<Link>,
    pub threads: Vec<Thread>,
    pub signals: Vec<Signal>,
    pub stats: Stats,
    /// The domain's declaration of the traits its nodes carry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intrinsics: Option<Namespace>,
    /// The preloaded annotation namespaces; the others load on demand.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<Namespace>,
    /// What each namespace says about the graph as a whole.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: Layers,
    #[serde(rename = "annotationErrors", skip_serializing_if = "Vec::is_empty")]
    pub annotation_errors: Vec<AnnotationError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Value>,
}

/// A container: a branch of the drawn tree.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: String,
    pub name: String,
    pub label: String,
    pub path: String,
    pub depth: usize,
    pub containment_parent: Slot,
    pub collapsed: bool,
    pub tree_parent: Slot,
    pub root: usize,
    pub rank: usize,
    pub layer: usize,
    pub component: usize,
    pub in_cycle: bool,
    pub trunk: bool,
    pub branch_weight: Number,
    pub reach: usize,
    pub fan_in: usize,
    pub fan_out: usize,
    /// Its centrality, where the strategy ranks by one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<Number>,
    pub totals: Totals,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// Its own traits.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub traits: Values,
    /// Each declared trait aggregated over it and everything below, folded content included.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub trait_rollup: Values,
    /// Its own annotations, by namespace.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: Layers,
    /// Each declared key aggregated over it and everything below, folded content included.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rollup: Layers,
}

/// What lies below a container, folded parts included.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub containers: usize,
    pub units: usize,
    pub elements: usize,
    pub size: Number,
    pub worst_severity: Option<Severity>,
}

/// A unit: a blossom.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unit {
    pub id: String,
    pub name: String,
    pub label: String,
    pub container: usize,
    pub size: Number,
    pub aggregated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// Its own traits; none on an aggregated unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub traits: Values,
    /// Each declared trait aggregated over it and its elements; none on an aggregated unit.
    #[serde(rename = "traitRollup", skip_serializing_if = "BTreeMap::is_empty")]
    pub trait_rollup: Values,
    /// Its own annotations; none on an aggregated unit, which stands for many.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: Layers,
    /// Each declared key aggregated over it and its elements; none on an aggregated unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rollup: Layers,
}

/// An element: a bright point inside a unit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Element {
    pub id: String,
    pub name: String,
    pub label: String,
    pub unit: usize,
    pub size: Number,
    pub signal: Slot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// Its own traits.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub traits: Values,
    /// Its own annotations, by namespace.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: Layers,
}

/// A relation lifted to units and summed per label.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub weight: Number,
}

/// An aggregated relation between containers that is not a branch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Thread {
    pub from: usize,
    pub to: usize,
    pub weight: Number,
}

/// A graph signal translated to projection indices.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Signal {
    pub id: String,
    pub kind: String,
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub containers: Vec<usize>,
    pub units: Vec<usize>,
    pub elements: Vec<usize>,
    pub links: Vec<[usize; 2]>,
}

/// Global figures of the projection.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub ranks: usize,
    pub has_cycles: bool,
    pub inside_links: Number,
    pub branch_links: Number,
    pub thread_links: Number,
    /// Weight of the links that do not order: a label outside the strategy's relations.
    pub other_links: Number,
}
