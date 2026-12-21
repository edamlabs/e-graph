//! `containment` draws the containment itself (spec 04 §4b), whatever relations the graph carries.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed parse or projection is the test failing"
)]

use std::collections::BTreeMap;

use crate::model::graph::Graph;
use crate::model::view::{Cut, View};
use serde_json::{Value, json};

/// R{A{A1{A11}}, B}, S; units a1 a2 | x1 x2 x3 | y1 | b1 | s1; relations cross containers: one into a descendant
/// (a1 → y1) and one from a container to its own (x2 → a2, the only branch).
fn graph() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "R", "label": "C", "name": "r" },
            { "id": "A", "label": "C", "name": "a", "parent": "R" },
            { "id": "A1", "label": "C", "name": "a1", "parent": "A" },
            { "id": "A11", "label": "C", "name": "a11", "parent": "A1" },
            { "id": "B", "label": "C", "name": "b", "parent": "R" },
            { "id": "S", "label": "C", "name": "s" },
            { "id": "a1", "label": "U", "name": "a1", "parent": "A", "metrics": { "size": 1 } },
            { "id": "a2", "label": "U", "name": "a2", "parent": "A", "metrics": { "size": 2 } },
            { "id": "x1", "label": "U", "name": "x1", "parent": "A1", "metrics": { "size": 10 } },
            { "id": "x2", "label": "U", "name": "x2", "parent": "A1", "metrics": { "size": 20 } },
            { "id": "x3", "label": "U", "name": "x3", "parent": "A1", "metrics": { "size": 30 } },
            { "id": "y1", "label": "U", "name": "y1", "parent": "A11", "metrics": { "size": 100 } },
            { "id": "b1", "label": "U", "name": "b1", "parent": "B", "metrics": { "size": 5 } },
            { "id": "s1", "label": "U", "name": "s1", "parent": "S", "metrics": { "size": 7 } }
        ],
        "edges": [
            { "from": "x1", "to": "b1", "label": "r" },
            { "from": "y1", "to": "s1", "label": "r" },
            { "from": "b1", "to": "s1", "label": "r" },
            { "from": "a1", "to": "y1", "label": "r", "weight": 2 },
            { "from": "x2", "to": "a2", "label": "r", "weight": 2 }
        ]
    }))
    .unwrap()
}

fn projection() -> Value {
    let view: View = serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit" },
        "strategy": { "type": "containment" },
        "metrics": { "unitSize": "size" }
    }))
    .unwrap();
    serde_json::to_value(crate::project(&graph(), &view, &Cut::default()).unwrap()).unwrap()
}

/// Each container's fields by id, every index replaced by the id it points at.
fn fields(projection: &Value) -> BTreeMap<String, Value> {
    let containers = projection["containers"].as_array().unwrap();
    let id = |index: &Value| {
        index
            .as_i64()
            .filter(|&i| i >= 0)
            .map(|i| containers[usize::try_from(i).unwrap()]["id"].clone())
    };
    containers
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let row = json!({
                "treeParent": id(&c["treeParent"]), "root": id(&c["root"]), "rank": c["rank"], "layer": c["layer"],
                "ownComponent": c["component"] == json!(i), "inCycle": c["inCycle"], "trunk": c["trunk"],
                "branchWeight": c["branchWeight"], "reach": c["reach"], "fanIn": c["fanIn"], "fanOut": c["fanOut"],
            });
            (c["id"].as_str().unwrap().to_owned(), row)
        })
        .collect()
}

fn row(parent: Option<&str>, root: &str, depth: u64, trunk: bool, branch: u64, reach: u64, fan: (u64, u64)) -> Value {
    json!({
        "treeParent": parent, "root": root, "rank": depth, "layer": depth, "ownComponent": true, "inCycle": false,
        "trunk": trunk, "branchWeight": branch, "reach": reach, "fanIn": fan.0, "fanOut": fan.1,
    })
}

#[test]
fn containment_draws_the_containment_tree() {
    let expected: BTreeMap<String, Value> = [
        ("R", row(None, "R", 0, true, 0, 4, (2, 0))),
        ("A", row(Some("R"), "R", 1, false, 0, 2, (1, 1))),
        ("A1", row(Some("A"), "R", 2, false, 2, 1, (1, 1))),
        ("A11", row(Some("A1"), "R", 3, false, 0, 0, (0, 1))),
        ("B", row(Some("R"), "R", 1, false, 0, 0, (0, 1))),
        ("S", row(None, "S", 0, false, 0, 0, (0, 0))),
    ]
    .into_iter()
    .map(|(id, row)| (id.to_owned(), row))
    .collect();
    assert_eq!(fields(&projection()), expected);
}

#[test]
fn containment_branches_the_relation_to_the_container_and_threads_every_other() {
    let projection = projection();
    let containers = projection["containers"].as_array().unwrap();
    let name = |i: &Value| {
        containers[usize::try_from(i.as_u64().unwrap()).unwrap()]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut threads: Vec<(String, String, f64)> = projection["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (name(&t["from"]), name(&t["to"]), t["weight"].as_f64().unwrap()))
        .collect();
    threads.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let expected = [("A", "A11", 2.0), ("A1", "B", 1.0), ("A11", "S", 1.0), ("B", "S", 1.0)]
        .map(|(a, b, w)| (a.to_owned(), b.to_owned(), w));
    assert_eq!(threads, expected);
    assert_eq!(projection["stats"]["branchLinks"], json!(2));
    assert_eq!(projection["stats"]["threadLinks"], json!(5));
    let links: f64 = projection["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["weight"].as_f64().unwrap())
        .sum();
    assert_eq!(
        links, 7.0,
        "inside 0 + branches 2 + threads 5: the split the viewer checks"
    );
}
