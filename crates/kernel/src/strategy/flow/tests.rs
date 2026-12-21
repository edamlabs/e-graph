//! `flow` draws a process (spec 04 §4c): loops cut at their back-edge, generations as layers, nothing hidden.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed parse or projection is the test failing"
)]

use std::collections::BTreeMap;

use crate::model::graph::Graph;
use crate::model::view::{Cut, View};
use serde_json::{Value, json};

/// Containers S A B C D E, one unit each (lowercase); s → a → b → c, b → a (a loop), a → d → c, E alone.
fn nodes() -> Vec<Value> {
    ["S", "A", "B", "C", "D", "E"]
        .iter()
        .zip(1..)
        .flat_map(|(id, size)| {
            [
                json!({ "id": id, "label": "C", "name": id.to_lowercase() }),
                json!({ "id": id.to_lowercase(), "label": "U", "name": id.to_lowercase(), "parent": id,
                        "metrics": { "size": 10 - size } }),
            ]
        })
        .collect()
}

fn edges() -> Vec<Value> {
    [
        ("s", "a", 1),
        ("a", "b", 2),
        ("b", "a", 1),
        ("b", "c", 1),
        ("a", "d", 1),
        ("d", "c", 3),
    ]
    .map(|(from, to, weight)| json!({ "from": from, "to": to, "label": "next", "weight": weight }))
    .to_vec()
}

fn projection(nodes: &[Value], edges: &[Value]) -> Value {
    let graph: Graph =
        serde_json::from_value(json!({ "schema": "graph/0.1", "nodes": nodes, "edges": edges })).unwrap();
    let view: View = serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit" },
        "strategy": { "type": "flow", "relations": ["next"] },
        "metrics": { "unitSize": "size" }
    }))
    .unwrap();
    serde_json::to_value(crate::project(&graph, &view, &Cut::default()).unwrap()).unwrap()
}

/// Each container's drawn fields by id, every index replaced by the id it points at.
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
        .map(|c| {
            let row = json!({
                "treeParent": id(&c["treeParent"]), "root": id(&c["root"]), "rank": c["rank"], "layer": c["layer"],
                "inCycle": c["inCycle"], "trunk": c["trunk"], "branchWeight": c["branchWeight"], "reach": c["reach"],
                "fanIn": c["fanIn"], "fanOut": c["fanOut"],
            });
            (c["id"].as_str().unwrap().to_owned(), row)
        })
        .collect()
}

fn row(parent: Option<&str>, root: &str, layer: u64, cycle: bool, branch: u64, reach: u64, fan: (u64, u64)) -> Value {
    json!({
        "treeParent": parent, "root": root, "rank": layer, "layer": layer, "inCycle": cycle,
        "trunk": root == "S" && parent.is_none(), "branchWeight": branch, "reach": reach, "fanIn": fan.0,
        "fanOut": fan.1,
    })
}

#[test]
fn flow_layers_generations_and_hangs_each_step_from_its_heaviest_forward_predecessor() {
    let expected: BTreeMap<String, Value> = [
        ("S", row(None, "S", 0, false, 0, 4, (1, 0))),
        ("A", row(Some("S"), "S", 1, true, 1, 3, (2, 2))),
        ("B", row(Some("A"), "S", 2, true, 2, 1, (2, 1))),
        ("D", row(Some("A"), "S", 2, false, 1, 1, (1, 1))),
        ("C", row(Some("D"), "S", 3, false, 3, 0, (0, 2))),
        ("E", row(None, "E", 0, false, 0, 0, (0, 0))),
    ]
    .into_iter()
    .map(|(id, row)| (id.to_owned(), row))
    .collect();
    assert_eq!(fields(&projection(&nodes(), &edges())), expected);
}

#[test]
fn flow_keeps_the_loop_and_every_unbranched_relation_as_threads() {
    let projection = projection(&nodes(), &edges());
    let containers = projection["containers"].as_array().unwrap();
    let name = |i: &Value| {
        containers[usize::try_from(i.as_u64().unwrap()).unwrap()]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut threads: Vec<(String, String)> = projection["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (name(&t["from"]), name(&t["to"])))
        .collect();
    threads.sort();
    assert_eq!(
        threads,
        [("B".to_owned(), "A".to_owned()), ("B".to_owned(), "C".to_owned())]
    );
    assert_eq!(projection["stats"]["hasCycles"], json!(true));
}

#[test]
fn flow_does_not_depend_on_input_order() {
    let reversed = |mut list: Vec<Value>| {
        list.reverse();
        list
    };
    assert_eq!(
        projection(&reversed(nodes()), &reversed(edges())),
        projection(&nodes(), &edges())
    );
}
