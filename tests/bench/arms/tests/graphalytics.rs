//! The Graphalytics reader: a dataset directory as a `graph/0.1` document, typed when it carries its sidecars.

#![allow(clippy::unwrap_used, reason = "a failed read is the test failing")]

use std::path::{Path, PathBuf};

use arms::graphalytics::Dataset;

fn resource(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

#[test]
fn dataset_reads_the_label_and_type_sidecars() {
    let dataset = Dataset::read(&resource("tests/resources/tiny-typed")).unwrap();
    let nodes: Vec<_> = dataset
        .graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.label.as_str(), node.name.as_str()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("1", "Person", "person:10"),
            ("2", "Person", "person:11"),
            ("3", "Tag", "tag:7"),
            ("4", "Post", "post:9"),
        ]
    );
    let edges: Vec<_> = dataset.graph.edges.iter().map(|edge| edge.label.as_str()).collect();
    assert_eq!(edges, ["knows", "knows", "hasInterest", "hasCreator"]);
}

#[test]
fn dataset_without_sidecars_stays_one_label_and_one_type() {
    let dataset = Dataset::read(&resource("tests/resources/tiny")).unwrap();
    assert!(
        dataset
            .graph
            .nodes
            .iter()
            .all(|node| node.label == "Vertex" && node.name == node.id)
    );
    assert!(dataset.graph.edges.iter().all(|edge| edge.label == "EDGE"));
}
