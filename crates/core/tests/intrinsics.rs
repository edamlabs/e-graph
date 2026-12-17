//! Intrinsics: the traits a domain gives its nodes by parsing them — declared once, checked like annotations, rolled
//! up and projected always, whatever the view preloads.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed parse or projection is the test failing"
)]

use egraph_core::error::Code;
use egraph_core::model::graph::Graph;
use egraph_core::model::view::{Cut, View};
use serde_json::{Value, json};

fn view() -> View {
    serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit", "E": "element" },
        "strategy": { "type": "containment" }
    }))
    .unwrap()
}

fn intrinsics() -> Value {
    json!({
        "name": "toy", "version": "1", "provenance": "egraph-toy@1",
        "rollup": { "async": "count", "kind": "set", "exported": "any" }
    })
}

/// `c` ⊃ (`d` ⊃ `u2` ⊃ `e2`, `u1` ⊃ (`e1`, `e3`)): traits on elements and on one unit.
fn graph(extra: &Value) -> Graph {
    let mut value = json!({
        "schema": "graph/0.1",
        "intrinsics": intrinsics(),
        "nodes": [
            { "id": "c", "label": "C", "name": "c" },
            { "id": "d", "label": "C", "name": "d", "parent": "c" },
            { "id": "u1", "label": "U", "name": "u1", "parent": "c", "traits": { "exported": true } },
            { "id": "u2", "label": "U", "name": "u2", "parent": "d" },
            { "id": "e1", "label": "E", "name": "e1", "parent": "u1", "traits": { "async": true, "kind": "method" } },
            { "id": "e3", "label": "E", "name": "e3", "parent": "u1", "traits": { "kind": "function" } },
            { "id": "e2", "label": "E", "name": "e2", "parent": "u2", "traits": { "async": true, "kind": "nested", "owner": "x" } }
        ],
        "edges": []
    });
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(value).unwrap()
}

fn code(graph: &Graph) -> Option<Code> {
    egraph_core::validate(graph, &view()).err().map(|e| e.code)
}

fn projected(graph: &Graph) -> Value {
    serde_json::to_value(egraph_core::project(graph, &view(), &Cut::default()).unwrap()).unwrap()
}

fn find<'v>(value: &'v Value, role: &str, id: &str) -> &'v Value {
    value[role]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap()
}

///// VALIDATION /////

#[test]
fn validation_traits_without_intrinsics() {
    let mut g = graph(&json!({}));
    g.intrinsics = None;
    assert_eq!(code(&g), Some(Code::UndeclaredIntrinsics));
}

#[test]
fn validation_a_namespace_may_not_take_the_intrinsics_name() {
    let taken = json!({ "namespaces": [{ "name": "toy", "version": "1", "provenance": "probe:toy@1" }] });
    assert_eq!(code(&graph(&taken)), Some(Code::ReservedNamespace));
}

#[test]
fn validation_a_trait_that_does_not_fit_its_rollup() {
    let mut g = graph(&json!({}));
    g.nodes[2].traits.insert("exported".into(), json!("yes"));
    assert_eq!(code(&g), Some(Code::InvalidRollup));
}

#[test]
fn validation_declared_traits_pass_and_undeclared_keys_are_free() {
    assert_eq!(code(&graph(&json!({}))), None);
}

#[test]
fn validation_intrinsics_without_traits_pass() {
    let mut g = graph(&json!({}));
    g.nodes.iter_mut().for_each(|n| n.traits.clear());
    assert_eq!(code(&g), None);
}

///// PROJECTION /////

#[test]
fn projection_rolls_traits_up_the_containment() {
    let p = projected(&graph(&json!({})));
    assert_eq!(
        find(&p, "containers", "c")["traitRollup"],
        json!({ "async": 2, "kind": ["function", "method", "nested"], "exported": true })
    );
    assert_eq!(
        find(&p, "containers", "d")["traitRollup"],
        json!({ "async": 1, "kind": ["nested"] })
    );
    assert_eq!(
        find(&p, "units", "u1")["traitRollup"],
        json!({ "async": 1, "kind": ["function", "method"], "exported": true })
    );
}

#[test]
fn projection_carries_own_traits_and_the_declaration() {
    let p = projected(&graph(&json!({})));
    assert_eq!(
        find(&p, "elements", "e2")["traits"],
        json!({ "async": true, "kind": "nested", "owner": "x" })
    );
    assert!(find(&p, "elements", "e2").get("traitRollup").is_none());
    assert_eq!(find(&p, "units", "u1")["traits"], json!({ "exported": true }));
    assert_eq!(p["intrinsics"]["name"], "toy");
}

#[test]
fn projection_traits_ignore_the_preload() {
    let p = projected(&graph(&json!({})));
    assert!(p.get("namespaces").is_none());
    assert!(find(&p, "containers", "c").get("traitRollup").is_some());
}

#[test]
fn projection_folded_content_still_rolls_up() {
    let g = graph(&json!({}));
    let cut: Cut = serde_json::from_value(json!({ "collapsed": ["c"] })).unwrap();
    let p = serde_json::to_value(egraph_core::project(&g, &view(), &cut).unwrap()).unwrap();
    assert_eq!(p["containers"][0]["traitRollup"]["async"], json!(2));
}

///// DIGEST /////

#[test]
fn digest_changes_with_traits() {
    let g = graph(&json!({}));
    let mut other = g.clone();
    other.nodes[4].traits.insert("async".into(), json!(false));
    assert_ne!(egraph_core::digest(&g), egraph_core::digest(&other));
}
