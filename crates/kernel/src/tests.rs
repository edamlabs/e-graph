//! Structural parity with Archify: every container's trunk, parents, roots, ranks, layers, cycles and reach, and

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]
//! the thread list, equal the oracle's output (`tests/acceptance/oracle`) on every dataset. Committed projections stay fresh.

use std::fs;
use std::path::PathBuf;

use crate::model::graph::Graph;
use crate::model::view::{Cut, View};
use serde_json::Value;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/resources/domains/code/archify")
}

/// Every dataset directory, sorted: a new one is tested by being there.
fn datasets() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn read(dataset: &str, file: &str) -> String {
    let path = root().join(dataset).join(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn project(dataset: &str) -> String {
    let graph: Graph = serde_json::from_str(&read(dataset, "graph.json")).unwrap();
    let view: View = serde_json::from_str(&read(dataset, "view.json")).unwrap();
    format!(
        "{}\n",
        serde_json::to_string_pretty(&crate::project(&graph, &view, &Cut::default()).unwrap()).unwrap()
    )
}

fn column(projection: &Value, key: &str) -> Vec<Value> {
    projection["containers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c[key].clone())
        .collect()
}

fn threads(list: &Value) -> Vec<(u64, u64, f64)> {
    let mut out: Vec<(u64, u64, f64)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["from"].as_u64().unwrap(),
                t["to"].as_u64().unwrap(),
                t["weight"].as_f64().unwrap(),
            )
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

#[test]
fn structure_matches_oracle() {
    for dataset in datasets().iter().map(String::as_str) {
        let projection: Value = serde_json::from_str(&project(dataset)).unwrap();
        let oracle: Value = serde_json::from_str(&read(dataset, "oracle.json")).unwrap();
        let names: Vec<Value> = oracle["modules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["path"].clone())
            .collect();
        assert_eq!(column(&projection, "name"), names, "{dataset}: container order");
        for (ours, theirs) in [
            ("treeParent", "parent"),
            ("root", "rootOf"),
            ("rank", "rank"),
            ("layer", "layer"),
            ("inCycle", "inCycle"),
            ("reach", "reach"),
        ] {
            assert_eq!(
                column(&projection, ours),
                *oracle[theirs].as_array().unwrap(),
                "{dataset}: {ours}"
            );
        }
        let trunk = column(&projection, "trunk")
            .iter()
            .position(|t| t == &Value::Bool(true));
        assert_eq!(
            trunk,
            oracle["trunk"].as_u64().map(|t| usize::try_from(t).unwrap()),
            "{dataset}: trunk"
        );
        assert_eq!(
            threads(&projection["threads"]),
            threads(&oracle["threads"]),
            "{dataset}: threads"
        );
        assert_eq!(
            projection["stats"]["insideLinks"], oracle["insideDeps"],
            "{dataset}: inside links"
        );
    }
}

#[test]
fn committed_projections_are_fresh() {
    for dataset in datasets().iter().map(String::as_str) {
        assert_eq!(
            project(dataset),
            read(dataset, "projection.json"),
            "{dataset}: run `make project`"
        );
    }
}
