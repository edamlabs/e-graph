//! The browser door projects an annotated graph to the very bytes the CLI writes: namespaces and roll-ups included.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed read or projection is the test failing"
)]

use std::fs;
use std::path::PathBuf;

fn contracts(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/resources/contracts")
        .join(name);
    fs::read_to_string(path).unwrap()
}

#[test]
fn project_text_carries_annotations_and_rollups() {
    let text = crate::project_text(
        &contracts("annotated/graph.json"),
        &contracts("annotated/view.json"),
        "{}",
    )
    .unwrap();
    assert_eq!(text, contracts("annotated/projection.json"));
}

#[test]
fn project_text_words_a_parse_failure_with_the_door_code() {
    let error = crate::project_text("not json", &contracts("view.json"), "{}").unwrap_err();
    assert!(error.starts_with("parse: graph: "), "{error}");
}

#[test]
fn validate_text_refuses_a_value_under_an_undeclared_namespace() {
    let graph = contracts("annotated/graph.json").replace(
        "\"acme.risk\": {\n          \"score\": 4",
        "\"ghost\": {\n          \"score\": 4",
    );
    let error = crate::validate_text(&graph, &contracts("view.json")).unwrap_err();
    assert!(error.starts_with("undeclared-namespace: "), "{error}");
}
