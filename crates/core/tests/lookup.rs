//! The lazy door's index: what a node, or the subtree under it, carries in the extrinsic layers the projection left out.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed parse or lookup is the test failing"
)]

use egraph_core::error::Code;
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

/// `c` ⊃ (`d` ⊃ `u2` ⊃ `e2`, `u1` ⊃ `e1`); `risk` sums `score`, `tags` gathers `tag`; nothing preloaded.
fn graph() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "c", "label": "C", "name": "c" },
            { "id": "d", "label": "C", "name": "d", "parent": "c" },
            { "id": "u1", "label": "U", "name": "u1", "parent": "c" },
            { "id": "u2", "label": "U", "name": "u2", "parent": "d" },
            { "id": "e1", "label": "E", "name": "e1", "parent": "u1" },
            { "id": "e2", "label": "E", "name": "e2", "parent": "u2" }
        ],
        "edges": [],
        "namespaces": [
            { "name": "risk", "version": "1", "provenance": "probe:risk@1", "rollup": { "score": "sum" } },
            { "name": "tags", "version": "1", "provenance": "probe:tags@1", "rollup": { "tag": "set" } }
        ],
        "annotations": { "nodes": {
            "e1": { "risk": { "score": 2 }, "tags": { "tag": "io" } },
            "e2": { "risk": { "score": 3 } },
            "u2": { "tags": { "tag": "hot" } }
        } }
    }))
    .unwrap()
}

fn lookup() -> Lookup {
    Lookup::build(graph(), &view()).unwrap()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|&n| n.to_owned()).collect()
}

fn slice(node: &str, depth: Depth, namespaces: &[&str]) -> Value {
    serde_json::to_value(lookup().run(node, depth, &names(namespaces)).unwrap()).unwrap()
}

#[test]
fn node_depth_answers_only_its_own_layers() {
    assert_eq!(
        slice("e1", Depth::Node, &[]),
        json!({ "node": "e1", "layers": { "e1": { "risk": { "score": 2 }, "tags": { "tag": "io" } } } })
    );
}

#[test]
fn subtree_answers_every_annotated_node_below_and_every_rollup() {
    assert_eq!(
        slice("d", Depth::Subtree, &[]),
        json!({
            "node": "d",
            "layers": { "e2": { "risk": { "score": 3 } }, "u2": { "tags": { "tag": "hot" } } },
            "rollups": {
                "d": { "risk": { "score": 3 }, "tags": { "tag": ["hot"] } },
                "u2": { "risk": { "score": 3 }, "tags": { "tag": ["hot"] } }
            }
        })
    );
}

#[test]
fn the_rollup_covers_every_namespace_whatever_the_view_preloads() {
    let value = slice("c", Depth::Subtree, &[]);
    assert_eq!(
        value["rollups"]["c"],
        json!({ "risk": { "score": 5 }, "tags": { "tag": ["hot", "io"] } })
    );
}

#[test]
fn a_namespace_filter_keeps_only_the_named_layers() {
    let value = slice("c", Depth::Subtree, &["tags"]);
    assert_eq!(
        value["layers"],
        json!({ "e1": { "tags": { "tag": "io" } }, "u2": { "tags": { "tag": "hot" } } })
    );
    assert_eq!(value["rollups"]["c"], json!({ "tags": { "tag": ["hot", "io"] } }));
}

#[test]
fn node_depth_brings_the_rollup_without_the_layers_below() {
    assert_eq!(
        slice("d", Depth::Node, &[]),
        json!({ "node": "d", "rollups": { "d": { "risk": { "score": 3 }, "tags": { "tag": ["hot"] } } } })
    );
}

#[test]
fn an_element_with_nothing_annotated_answers_empty() {
    assert_eq!(slice("e2", Depth::Node, &["tags"]), json!({ "node": "e2" }));
}

#[test]
fn an_unknown_node_is_refused_with_its_code() {
    let error = lookup().run("nope", Depth::Node, &[]).unwrap_err();
    assert_eq!(error.code, Code::UnknownNode);
}

#[test]
fn an_undeclared_namespace_is_refused_with_its_code() {
    let error = lookup().run("c", Depth::Subtree, &names(&["ghost"])).unwrap_err();
    assert_eq!(error.code, Code::UndeclaredNamespace);
}

#[test]
fn an_invalid_graph_is_refused_at_build() {
    let mut graph = graph();
    graph.nodes[1].parent = Some("ghost".to_owned());
    assert_eq!(Lookup::build(graph, &view()).unwrap_err().code, Code::UnknownParent);
}

#[test]
fn the_lookup_keeps_the_graph_it_indexes() {
    assert_eq!(lookup().graph().nodes.len(), 6);
}

#[test]
fn a_node_reaches_itself_or_everything_under_it_depth_first() {
    let lookup = lookup();
    let ids = |node: &str, depth| {
        lookup
            .reach(node, depth)
            .unwrap()
            .iter()
            .map(|n| n.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("d", Depth::Node), ["d"]);
    assert_eq!(ids("c", Depth::Subtree), ["c", "d", "u2", "e2", "u1", "e1"]);
    assert_eq!(lookup.reach("nope", Depth::Node).unwrap_err().code, Code::UnknownNode);
}

#[test]
fn a_cut_keeps_the_nodes_reached_and_the_edges_between_them() {
    let mut graph = graph();
    graph.edges = serde_json::from_value(json!([
        { "from": "u1", "to": "u2", "label": "uses" },
        { "from": "e2", "to": "u2", "label": "uses" },
        { "from": "e2", "to": "e1", "label": "uses" }
    ]))
    .unwrap();
    let lookup = Lookup::build(graph, &view()).unwrap();
    let cut = |node: &str, depth| {
        let (nodes, edges) = lookup.cut(node, depth).unwrap();
        (
            nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            edges
                .iter()
                .map(|e| (e.from.as_str(), e.to.as_str()))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(cut("d", Depth::Subtree), (vec!["d", "u2", "e2"], vec![("e2", "u2")]));
    assert_eq!(cut("d", Depth::Node), (vec!["d"], vec![]));
    assert_eq!(cut("c", Depth::Subtree).1.len(), 3);
    assert_eq!(lookup.cut("nope", Depth::Node).unwrap_err().code, Code::UnknownNode);
}
