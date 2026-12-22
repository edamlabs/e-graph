//! One case per error code: the core answers bad input with a typed error, never a panic.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]

use crate::error::Code;
use crate::model::graph::Graph;
use crate::model::view::View;
use serde_json::{Value, json};

fn view() -> Value {
    json!({ "schema": "view/0.1", "roles": { "C": "container", "U": "unit", "E": "element" },
            "strategy": { "type": "dependency-layers", "relations": ["r"] } })
}

fn graph(nodes: &Value, edges: &Value, signals: &Value) -> Value {
    json!({ "schema": "graph/0.1", "nodes": nodes, "edges": edges, "signals": signals })
}

fn code(graph: &Value, view: &Value) -> Option<Code> {
    let graph: Graph = serde_json::from_value(graph.clone()).unwrap();
    let view: View = serde_json::from_value(view.clone()).unwrap();
    crate::validate(&graph, &view).err().map(|e| e.code)
}

fn base() -> Value {
    json!([{ "id": "c", "label": "C", "name": "c" }, { "id": "u", "label": "U", "name": "u", "parent": "c" }])
}

#[test]
fn valid_graph_passes() {
    assert_eq!(code(&graph(&base(), &json!([]), &json!([])), &view()), None);
}

#[test]
fn unsupported_schema() {
    let mut g = graph(&base(), &json!([]), &json!([]));
    g["schema"] = json!("graph/9");
    assert_eq!(code(&g, &view()), Some(Code::UnsupportedSchema));
}

#[test]
fn duplicate_id() {
    let nodes = json!([{ "id": "c", "label": "C", "name": "a" }, { "id": "c", "label": "C", "name": "b" }]);
    assert_eq!(
        code(&graph(&nodes, &json!([]), &json!([])), &view()),
        Some(Code::DuplicateId)
    );
}

#[test]
fn reserved_id() {
    let g = |id: &str| {
        graph(
            &json!([{ "id": id, "label": "C", "name": "c" }]),
            &json!([]),
            &json!([]),
        )
    };
    let signal = graph(
        &base(),
        &json!([]),
        &json!([{ "id": "cycle:0", "kind": "k", "severity": "info", "nodes": ["c"] }]),
    );
    assert_eq!(
        [g("a#units"), g("cycle:0"), signal].map(|doc| code(&doc, &view())),
        [Some(Code::ReservedId); 3]
    );
    assert_eq!(code(&g("a#unit"), &view()), None);
}

#[test]
fn unknown_parent() {
    let nodes = json!([{ "id": "u", "label": "U", "name": "u", "parent": "nobody" }]);
    assert_eq!(
        code(&graph(&nodes, &json!([]), &json!([])), &view()),
        Some(Code::UnknownParent)
    );
}

#[test]
fn containment_cycle() {
    let nodes = json!([{ "id": "a", "label": "C", "name": "a", "parent": "b" }, { "id": "b", "label": "C", "name": "b", "parent": "a" }]);
    assert_eq!(
        code(&graph(&nodes, &json!([]), &json!([])), &view()),
        Some(Code::ContainmentCycle)
    );
}

#[test]
fn unknown_role() {
    let nodes = json!([{ "id": "x", "label": "Nothing", "name": "x" }]);
    assert_eq!(
        code(&graph(&nodes, &json!([]), &json!([])), &view()),
        Some(Code::UnknownRole)
    );
}

#[test]
fn role_violation() {
    let nodes = json!([{ "id": "u", "label": "U", "name": "u" }]);
    assert_eq!(
        code(&graph(&nodes, &json!([]), &json!([])), &view()),
        Some(Code::RoleViolation)
    );
}

#[test]
fn unknown_edge_node() {
    let edges = json!([{ "from": "u", "to": "ghost", "label": "r" }]);
    assert_eq!(
        code(&graph(&base(), &edges, &json!([])), &view()),
        Some(Code::UnknownEdgeNode)
    );
}

#[test]
fn unknown_signal_node() {
    let signals = json!([{ "id": "s", "kind": "k", "severity": "info", "nodes": ["ghost"] }]);
    assert_eq!(
        code(&graph(&base(), &json!([]), &signals), &view()),
        Some(Code::UnknownSignalNode)
    );
}

#[test]
fn invalid_weight() {
    let at = |w: f64| json!([{ "from": "u", "to": "u", "label": "r", "weight": w }]);
    for w in [0.0, -3.0, 2f64.powi(53) + 2.0] {
        assert_eq!(
            code(&graph(&base(), &at(w), &json!([])), &view()),
            Some(Code::InvalidWeight),
            "weight {w}"
        );
    }
}

#[test]
fn invalid_metric() {
    let mut v = view();
    v["metrics"] = json!({ "unitSize": "loc", "elementSize": "size", "elementOrder": "order" });
    let with = |loc: f64| {
        json!([{ "id": "c", "label": "C", "name": "c" },
               { "id": "u", "label": "U", "name": "u", "parent": "c", "metrics": { "loc": loc, "order": -7 } }])
    };
    for loc in [-5.0, 2f64.powi(53) + 2.0] {
        assert_eq!(
            code(&graph(&with(loc), &json!([]), &json!([])), &v),
            Some(Code::InvalidMetric),
            "loc {loc}"
        );
    }
    assert_eq!(
        code(&graph(&with(40.0), &json!([]), &json!([])), &v),
        None,
        "a negative order is fine"
    );
}
