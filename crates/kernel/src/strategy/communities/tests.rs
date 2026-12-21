//! `communities` draws associated containers (spec 04 §4d): Louvain groups, a maximum spanning forest, `PageRank`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed parse or projection is the test failing"
)]

use std::collections::{BTreeMap, BTreeSet};

use crate::model::graph::Graph;
use crate::model::view::{Cut, View};
use crate::strategy::communities::Communities;
use serde_json::{Value, json};

/// Containers P Q R and W X Y Z, one unit each (lowercase): a triangle p q r, a star around x closed by y z, and one
/// relation r → x between the two.
fn nodes() -> Vec<Value> {
    ["P", "Q", "R", "W", "X", "Y", "Z"]
        .iter()
        .flat_map(|id| {
            [
                json!({ "id": id, "label": "C", "name": id.to_lowercase() }),
                json!({ "id": id.to_lowercase(), "label": "U", "name": id.to_lowercase(), "parent": id,
                        "metrics": { "size": 1 } }),
            ]
        })
        .collect()
}

fn edges() -> Vec<Value> {
    [
        ("p", "q", 3),
        ("q", "p", 1),
        ("q", "r", 2),
        ("r", "p", 1),
        ("r", "x", 1),
        ("x", "y", 3),
        ("x", "z", 2),
        ("x", "w", 2),
        ("y", "z", 1),
    ]
    .map(|(from, to, weight)| json!({ "from": from, "to": to, "label": "near", "weight": weight }))
    .to_vec()
}

fn projection(nodes: &[Value], edges: &[Value]) -> Value {
    let graph: Graph =
        serde_json::from_value(json!({ "schema": "graph/0.1", "nodes": nodes, "edges": edges })).unwrap();
    let view: View = serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit" },
        "strategy": { "type": "communities", "relations": ["near"] },
        "metrics": { "unitSize": "size" }
    }))
    .unwrap();
    serde_json::to_value(crate::project(&graph, &view, &Cut::default()).unwrap()).unwrap()
}

fn containers(projection: &Value) -> &[Value] {
    projection["containers"].as_array().unwrap()
}

fn id(projection: &Value, index: &Value) -> Option<String> {
    index.as_i64().filter(|&i| i >= 0).map(|i| {
        containers(projection)[usize::try_from(i).unwrap()]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    })
}

/// Each container's drawn fields by id, every index replaced by the id it points at.
fn fields(projection: &Value) -> BTreeMap<String, Value> {
    containers(projection)
        .iter()
        .map(|c| {
            let row = json!({
                "treeParent": id(projection, &c["treeParent"]), "root": id(projection, &c["root"]),
                "rank": c["rank"], "layer": c["layer"], "inCycle": c["inCycle"], "trunk": c["trunk"],
                "branchWeight": c["branchWeight"], "reach": c["reach"], "fanIn": c["fanIn"], "fanOut": c["fanOut"],
            });
            (c["id"].as_str().unwrap().to_owned(), row)
        })
        .collect()
}

fn row(parent: Option<&str>, rank: u64, branch: u64, reach: u64, fan: u64) -> Value {
    json!({
        "treeParent": parent, "root": "X", "rank": rank, "layer": rank, "inCycle": false, "trunk": parent.is_none(),
        "branchWeight": branch, "reach": reach, "fanIn": fan, "fanOut": fan,
    })
}

#[test]
fn communities_hangs_the_spanning_forest_from_the_most_central_container() {
    let expected: BTreeMap<String, Value> = [
        ("X", row(None, 0, 0, 6, 4)),
        ("Y", row(Some("X"), 1, 3, 0, 2)),
        ("Z", row(Some("X"), 1, 2, 0, 2)),
        ("W", row(Some("X"), 1, 2, 0, 1)),
        ("R", row(Some("X"), 1, 1, 2, 3)),
        ("Q", row(Some("R"), 2, 2, 1, 2)),
        ("P", row(Some("Q"), 3, 4, 0, 2)),
    ]
    .into_iter()
    .map(|(id, row)| (id.to_owned(), row))
    .collect();
    assert_eq!(fields(&projection(&nodes(), &edges())), expected);
}

#[test]
fn communities_groups_each_dense_cluster_in_one_component() {
    let projection = projection(&nodes(), &edges());
    let mut groups: BTreeMap<u64, BTreeSet<String>> = BTreeMap::new();
    for c in containers(&projection) {
        groups
            .entry(c["component"].as_u64().unwrap())
            .or_default()
            .insert(c["id"].as_str().unwrap().to_owned());
    }
    let groups: BTreeSet<BTreeSet<String>> = groups.into_values().collect();
    let expected: BTreeSet<BTreeSet<String>> = [vec!["P", "Q", "R"], vec!["W", "X", "Y", "Z"]]
        .into_iter()
        .map(|g| g.into_iter().map(str::to_owned).collect())
        .collect();
    assert_eq!(groups, expected);
}

#[test]
fn communities_scores_by_pagerank_and_keeps_every_unbranched_relation_as_a_thread() {
    let projection = projection(&nodes(), &edges());
    let score: Vec<f64> = containers(&projection)
        .iter()
        .map(|c| c["score"].as_f64().unwrap())
        .collect();
    assert!((score.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    let mut threads: Vec<(Option<String>, Option<String>)> = projection["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (id(&projection, &t["from"]), id(&projection, &t["to"])))
        .collect();
    threads.sort();
    let named = |a: &str, b: &str| (Some(a.to_owned()), Some(b.to_owned()));
    assert_eq!(threads, [named("R", "P"), named("Y", "Z")]);
    assert_eq!(projection["strategy"], json!("communities"));
}

#[test]
fn communities_does_not_depend_on_input_order() {
    let reversed = |mut list: Vec<Value>| {
        list.reverse();
        list
    };
    assert_eq!(
        projection(&reversed(nodes()), &reversed(edges())),
        projection(&nodes(), &edges())
    );
}

#[test]
fn the_forest_spans_each_community_before_it_bridges_two_even_over_heavier_bridges() {
    let pairs: BTreeMap<(usize, usize), f64> = [((0, 1), 1.0), ((0, 2), 5.0), ((1, 2), 5.0)].into_iter().collect();
    assert_eq!(
        Communities::forest(3, &pairs, &[0, 0, 2]),
        [vec![1, 2], vec![0], vec![0]]
    );
}
