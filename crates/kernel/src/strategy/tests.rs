//! Phase 4: the synthetic nested case (`tests/resources/nested`) — containers inside containers, units, elements and
//! relations crossing them, a cycle among them — projects under `dependency-layers` and under `containment`, and each
//! projection holds together: one trunk, every index in range, the link weight split into inside, branch and thread.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use crate::model::graph::Graph;
use crate::model::view::{Cut, View};
use serde_json::Value;

fn read<T: serde::de::DeserializeOwned>(file: &str) -> T {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/resources/nested")
        .join(file);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn projection(view: &str) -> Value {
    let (graph, view): (Graph, View) = (read("graph.json"), read(view));
    crate::validate(&graph, &view).unwrap();
    serde_json::to_value(crate::project(&graph, &view, &Cut::default()).unwrap()).unwrap()
}

fn holds(projection: &Value) {
    let count = |key: &str| projection[key].as_array().unwrap().len();
    let within = |key: &str, field: &str, bound: usize| {
        projection[key]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| (row[field].as_u64().unwrap() as usize) < bound)
    };
    let containers = count("containers");
    assert_eq!((containers, count("units"), count("elements")), (6, 8, 2));
    assert_eq!(
        projection["containers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["trunk"] == Value::Bool(true))
            .count(),
        1
    );
    assert!(within("units", "container", containers) && within("elements", "unit", count("units")));
    assert!(within("links", "from", count("units")) && within("links", "to", count("units")));
    assert!(within("threads", "from", containers) && within("threads", "to", containers));
    let weight: f64 = projection["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["weight"].as_f64().unwrap())
        .sum();
    let stats = &projection["stats"];
    let split: f64 = ["insideLinks", "branchLinks", "threadLinks"]
        .iter()
        .map(|key| stats[key].as_f64().unwrap())
        .sum();
    assert_eq!(split, weight);
    assert!(weight > 0.0);
}

#[test]
fn the_nested_case_holds_under_dependency_layers() {
    let projection = projection("layers.json");
    assert_eq!(projection["strategy"], "dependency-layers");
    assert_eq!(projection["stats"]["hasCycles"], Value::Bool(true));
    holds(&projection);
}

#[test]
fn the_nested_case_holds_under_containment() {
    let projection = projection("containment.json");
    assert_eq!(projection["strategy"], "containment");
    holds(&projection);
}
