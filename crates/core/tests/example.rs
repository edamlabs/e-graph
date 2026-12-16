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
