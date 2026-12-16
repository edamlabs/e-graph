//! The contract example projects to exactly the committed projection, byte for byte.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use egraph_core::model::graph::Graph;
use egraph_core::model::view::{Cut, View};

fn resource(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/resources/contracts")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn example_projects_to_committed_bytes() {
    let graph: Graph = serde_json::from_str(&resource("graph.json")).unwrap();
    let view: View = serde_json::from_str(&resource("view.json")).unwrap();
    let projection = egraph_core::project(&graph, &view, &Cut::default()).unwrap();
    let text = format!("{}\n", serde_json::to_string_pretty(&projection).unwrap());
    assert_eq!(text, resource("projection.json"));
}

#[test]
fn cycle_signals_name_each_cycle_once() {
    let graph: Graph = serde_json::from_value(serde_json::json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "a", "label": "C", "name": "a" }, { "id": "b", "label": "C", "name": "b" },
            { "id": "c", "label": "C", "name": "c" },
            { "id": "ua", "label": "U", "name": "ua", "parent": "a" }, { "id": "ub", "label": "U", "name": "ub", "parent": "b" },
            { "id": "uc", "label": "U", "name": "uc", "parent": "c" }
        ],
        "edges": [
            { "from": "ua", "to": "ub", "label": "r" }, { "from": "ub", "to": "ua", "label": "r" },
            { "from": "uc", "to": "ua", "label": "r" }
        ]
    }))
    .unwrap();
    let view: View = serde_json::from_value(serde_json::json!({
        "schema": "view/0.1", "roles": { "C": "container", "U": "unit" },
        "strategy": { "type": "dependency-layers", "relations": ["r"], "emitCycleSignals": true }
    }))
    .unwrap();
    let projection = egraph_core::project(&graph, &view, &Cut::default()).unwrap();
    let cycles: Vec<_> = projection.signals.iter().filter(|s| s.kind == "graph/cycle").collect();
    assert_eq!(cycles.len(), 1);
    assert_eq!(cycles[0].containers, vec![0, 1]);
    assert!(
        projection.containers[..2]
            .iter()
            .all(|c| c.in_cycle && c.totals.worst_severity.is_some())
    );
    assert!(!projection.containers[2].in_cycle);
}
