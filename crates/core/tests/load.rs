//! What a node and its subtree weigh: the tables built once agree with a naive walk of the subtree, for every node.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed parse or lookup is the test failing"
)]

use std::collections::BTreeMap;

use egraph_core::error::Code;
use egraph_core::load::Load;
use egraph_core::lookup::Lookup;
use egraph_core::model::annotation::Depth;
use egraph_core::model::graph::Graph;
use egraph_core::model::view::View;
use serde_json::{Value, json};

fn view() -> View {
    serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit", "E": "element" },
        "strategy": { "type": "containment" }
    }))
    .unwrap()
}

fn node(id: &str, label: &str, parent: Option<&str>, source: &Value) -> Value {
    json!({ "id": id, "label": label, "name": id, "parent": parent, "source": source })
}

fn ranged(start: u64, end: u64) -> Value {
    json!({ "uri": "f.rs", "range": { "line": 1, "start": start, "end": end } })
}

fn file() -> Value {
    json!({ "uri": "f.rs", "hash": "00" })
}

/// Two roots; `r` ⊃ (`d` ⊃ (`f` file ⊃ `a`, `b`), `u` ⊃ `e`, `g`, `h`); `lone` has a range and nothing under it.
fn graph() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            node("r", "C", None, &Value::Null),
            node("d", "C", Some("r"), &Value::Null),
            node("f", "U", Some("d"), &file()),
            node("a", "E", Some("f"), &ranged(10, 40)),
            node("b", "E", Some("f"), &ranged(50, 55)),
            node("u", "U", Some("r"), &Value::Null),
            node("e", "E", Some("u"), &ranged(0, 7)),
            node("g", "E", Some("u"), &ranged(100, 101)),
            node("h", "E", Some("u"), &Value::Null),
            node("lone", "C", None, &ranged(5, 6))
        ],
        "edges": []
    }))
    .unwrap()
}

fn lookup() -> Lookup {
    Lookup::build(graph(), &view()).unwrap()
}

fn span(source: Option<&Value>) -> u64 {
    source
        .and_then(|s| s.get("range"))
        .map_or(0, |r| r["end"].as_u64().unwrap() - r["start"].as_u64().unwrap())
}

/// The reference: walk the subtree level by level through the parents.
fn naive(graph: &Graph, id: &str) -> Load {
    let mut levels = Vec::new();
    let mut bytes = 0;
    let mut frontier = vec![id.to_owned()];
    while !frontier.is_empty() {
        levels.push(frontier.len());
        let at: BTreeMap<_, _> = graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        bytes += frontier
            .iter()
            .map(|f| span(at[f.as_str()].source.as_ref()))
            .sum::<u64>();
        frontier = graph
            .nodes
            .iter()
            .filter(|n| n.parent.as_ref().is_some_and(|p| frontier.contains(p)))
            .map(|n| n.id.clone())
            .collect();
    }
    Load {
        nodes: levels.iter().sum(),
        levels,
        bytes,
    }
}

#[test]
fn every_subtree_weighs_what_a_naive_walk_counts() {
    let (graph, lookup) = (graph(), lookup());
    graph.nodes.iter().for_each(|n| {
        assert_eq!(
            lookup.load(&n.id, Depth::Subtree).unwrap(),
            naive(&graph, &n.id),
            "{}",
            n.id
        );
    });
}

#[test]
fn a_known_subtree_is_counted_level_by_level() {
    assert_eq!(
        lookup().load("r", Depth::Subtree).unwrap(),
        Load {
            nodes: 9,
            levels: vec![1, 2, 4, 2],
            bytes: 30 + 5 + 7 + 1,
        }
    );
}

#[test]
fn the_node_alone_is_one_node_and_its_own_span() {
    let lookup = lookup();
    assert_eq!(
        lookup.load("a", Depth::Node).unwrap(),
        Load {
            nodes: 1,
            levels: vec![1],
            bytes: 30
        }
    );
    assert_eq!(
        lookup.load("r", Depth::Node).unwrap(),
        Load {
            nodes: 1,
            levels: vec![1],
            bytes: 0
        }
    );
}

#[test]
fn a_file_without_a_range_counts_no_bytes() {
    assert_eq!(lookup().load("f", Depth::Node).unwrap().bytes, 0);
}

#[test]
fn an_unknown_node_is_refused() {
    let error = lookup().load("ghost", Depth::Subtree).unwrap_err();
    assert_eq!(error.code, Code::UnknownNode);
}

#[test]
fn a_load_serialises_with_its_three_fields() {
    assert_eq!(
        serde_json::to_value(lookup().load("u", Depth::Subtree).unwrap()).unwrap(),
        json!({ "nodes": 4, "levels": [1, 3], "bytes": 8 })
    );
}
