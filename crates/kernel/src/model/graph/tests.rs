//! A document with no annotations is untouched by the annotation door: read and written again, no field is added.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read or parse is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use crate::model::graph::Graph;

fn graphs() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/resources");
    let datasets = fs::read_dir(root.join("domains/code/archify"))
        .unwrap()
        .map(|e| e.unwrap().path());
    let contracts = std::iter::once(root.join("contracts"));
    let mut found: Vec<_> = datasets
        .chain(contracts)
        .map(|dir| dir.join("graph.json"))
        .filter(|path| path.is_file())
        .map(|path| (path.display().to_string(), fs::read_to_string(&path).unwrap()))
        .collect();
    found.sort();
    found
}

#[test]
fn no_committed_graph_gains_an_annotation_field_when_written_back() {
    let graphs = graphs();
    assert!(graphs.len() >= 5, "{} graphs found", graphs.len());
    for (name, text) in &graphs {
        let written = serde_json::to_value(serde_json::from_str::<Graph>(text).unwrap()).unwrap();
        for key in ["namespaces", "annotations", "annotationErrors"] {
            assert!(written.get(key).is_none(), "{name}: {key}");
        }
    }
}
