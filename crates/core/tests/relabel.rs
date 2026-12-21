//! `relabel/0.1`: labels renamed by a declared map, the rest of the graph untouched.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed parse or relabel is the test failing"
)]

use egraph_core::error::Code;
use egraph_core::model::graph::Graph;
use egraph_core::model::relabel::{Relabel, Unused};
use egraph_core::model::view::View;
use serde_json::{Value, json};

fn graph() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "m", "label": "Module", "name": "m" },
            { "id": "f", "label": "File", "name": "f", "parent": "m" },
            { "id": "k", "label": "Class", "name": "k", "parent": "f", "metrics": { "loc": 3.0 } },
            { "id": "s", "label": "Struct", "name": "s", "parent": "f" }
        ],
        "edges": [
            { "from": "k", "to": "s", "label": "calls", "weight": 2.0 },
            { "from": "s", "to": "k", "label": "imports" }
        ]
    }))
    .unwrap()
}

fn rules(value: &Value) -> Relabel {
    serde_json::from_value(value.clone()).unwrap()
}

fn view(roles: &Value) -> View {
    serde_json::from_value(json!({
        "schema": "view/0.1", "roles": roles, "strategy": { "type": "containment" }
    }))
    .unwrap()
}

fn labels(graph: &Graph) -> (Vec<&str>, Vec<&str>) {
    (
        graph.nodes.iter().map(|n| n.label.as_str()).collect(),
        graph.edges.iter().map(|e| e.label.as_str()).collect(),
    )
}

#[test]
fn rename_changes_labels_and_nothing_else() {
    let before = graph();
    let done = egraph_core::relabel(
        before.clone(),
        &rules(&json!({ "schema": "relabel/0.1", "nodes": { "Class": "Type" }, "edges": { "calls": "CALLS" } })),
    )
    .unwrap();
    assert_eq!(
        labels(&done.graph),
        (vec!["Module", "File", "Type", "Struct"], vec!["CALLS", "imports"])
    );
    let mut restored = done.graph.clone();
    restored.nodes[2].label = "Class".into();
    restored.edges[0].label = "calls".into();
    assert_eq!(restored, before);
    assert_eq!(done.unused, Unused::default());
}

#[test]
fn merge_two_labels_into_one() {
    let done = egraph_core::relabel(
        graph(),
        &rules(&json!({ "schema": "relabel/0.1", "nodes": { "Class": "Type", "Struct": "Type" } })),
    )
    .unwrap();
    assert_eq!(labels(&done.graph).0, vec!["Module", "File", "Type", "Type"]);
}

#[test]
fn unused_keys_are_reported_not_refused() {
    let done = egraph_core::relabel(
        graph(),
        &rules(&json!({
            "schema": "relabel/0.1",
            "nodes": { "Class": "Type", "Trait": "T" },
            "edges": { "extends": "EXTENDS" }
        })),
    )
    .unwrap();
    assert_eq!(done.unused.nodes, vec!["Trait"]);
    assert_eq!(done.unused.edges, vec!["extends"]);
}

#[test]
fn empty_target_is_refused() {
    let err = egraph_core::relabel(
        graph(),
        &rules(&json!({ "schema": "relabel/0.1", "edges": { "calls": "" } })),
    )
    .unwrap_err();
    assert_eq!(err.code, Code::EmptyLabel);
}

#[test]
fn unsupported_schema_is_refused() {
    let err = egraph_core::relabel(graph(), &rules(&json!({ "schema": "relabel/9" }))).unwrap_err();
    assert_eq!(err.code, Code::UnsupportedSchema);
}

#[test]
fn empty_map_is_the_identity() {
    let before = graph();
    let done = egraph_core::relabel(before.clone(), &rules(&json!({ "schema": "relabel/0.1" }))).unwrap();
    assert_eq!(done.graph, before);
    assert_eq!(done.unused, Unused::default());
}

#[test]
fn result_validates_against_a_view_of_the_new_labels() {
    let done = egraph_core::relabel(
        graph(),
        &rules(&json!({ "schema": "relabel/0.1", "nodes": { "Class": "Type", "Struct": "Type" } })),
    )
    .unwrap();
    let roles = json!({ "Module": "container", "File": "unit", "Type": "element" });
    egraph_core::validate(&done.graph, &view(&roles)).unwrap();
    let old = json!({ "Module": "container", "File": "unit", "Class": "element", "Struct": "element" });
    assert_eq!(
        egraph_core::validate(&done.graph, &view(&old)).unwrap_err().code,
        Code::UnknownRole
    );
}
