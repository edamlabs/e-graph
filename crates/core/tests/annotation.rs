//! The annotation door: validation, merge, digest and roll-up. The core holds no analysis, only what any annotator may say.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]

use egraph_core::error::Code;
use egraph_core::model::annotation::Document;
use egraph_core::model::graph::Graph;
use egraph_core::model::projection::Projection;
use egraph_core::model::view::{Cut, View};
use serde_json::{Value, json};

fn view_with(preload: &Value) -> View {
    serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit", "E": "element" },
        "strategy": { "type": "containment" },
        "annotations": { "preload": preload }
    }))
    .unwrap()
}

fn view() -> View {
    view_with(&json!(["*"]))
}

/// `c` ⊃ (`d` ⊃ `u2` ⊃ `e2`, `u1` ⊃ `e1`).
fn nodes() -> Value {
    json!([
        { "id": "c", "label": "C", "name": "c" },
        { "id": "d", "label": "C", "name": "d", "parent": "c" },
        { "id": "u1", "label": "U", "name": "u1", "parent": "c" },
        { "id": "u2", "label": "U", "name": "u2", "parent": "d" },
        { "id": "e1", "label": "E", "name": "e1", "parent": "u1" },
        { "id": "e2", "label": "E", "name": "e2", "parent": "u2" }
    ])
}

fn graph(extra: &Value) -> Graph {
    let mut value = json!({ "schema": "graph/0.1", "nodes": nodes(), "edges": [] });
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(value).unwrap()
}

fn declared(name: &str, rollup: &Value) -> Value {
    json!({ "name": name, "version": "1", "provenance": "probe:test@1", "rollup": rollup })
}

fn document(namespace: &Value, body: &Value) -> Document {
    let mut value = json!({ "schema": "annotation/0.1", "namespace": namespace });
    value.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
    serde_json::from_value(value).unwrap()
}

fn code(graph: &Graph) -> Option<Code> {
    egraph_core::validate(graph, &view()).err().map(|e| e.code)
}

fn merged(graph: Graph, documents: &[Document]) -> Graph {
    egraph_core::merge(graph, documents).unwrap()
}

fn merge_code(graph: Graph, documents: &[Document]) -> Code {
    egraph_core::merge(graph, documents).unwrap_err().code
}

fn project(graph: &Graph, cut: &Cut) -> Projection {
    egraph_core::project(graph, &view(), cut).unwrap()
}

fn as_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

///// VALIDATION /////

#[test]
fn validation_undeclared_namespace_in_graph_and_nodes() {
    let at_graph = graph(&json!({ "annotations": { "graph": { "ghost": { "k": 1 } } } }));
    let at_node = graph(&json!({ "annotations": { "nodes": { "c": { "ghost": { "k": 1 } } } } }));
    assert_eq!(code(&at_graph), Some(Code::UndeclaredNamespace));
    assert_eq!(code(&at_node), Some(Code::UndeclaredNamespace));
}

#[test]
fn validation_unknown_node() {
    let g = graph(&json!({
        "namespaces": [declared("p", &json!({}))],
        "annotations": { "nodes": { "nobody": { "p": { "k": 1 } } } }
    }));
    assert_eq!(code(&g), Some(Code::UnknownAnnotationNode));
}

#[test]
fn validation_duplicate_namespace_declaration() {
    let g = graph(&json!({ "namespaces": [declared("p", &json!({})), declared("p", &json!({}))] }));
    assert_eq!(code(&g), Some(Code::DuplicateNamespace));
}

#[test]
fn validation_rollup_on_values_that_do_not_fit() {
    let cases = [
        ("sum", json!("text")),
        ("min", json!(true)),
        ("max", json!([1])),
        ("any", json!(1)),
        ("all", json!("yes")),
        ("set", json!({ "a": 1 })),
        ("set", json!([[1]])),
    ];
    for (aggregation, value) in cases {
        let g = graph(&json!({
            "namespaces": [declared("p", &json!({ "k": aggregation }))],
            "annotations": { "nodes": { "e1": { "p": { "k": value } } } }
        }));
        assert_eq!(code(&g), Some(Code::InvalidRollup), "{aggregation} on {value}");
    }
}

#[test]
fn validation_values_that_fit_pass() {
    let g = graph(&json!({
        "namespaces": [declared("p", &json!({ "s": "sum", "a": "any", "t": "set", "n": "count", "m": "max" }))],
        "annotations": { "nodes": {
            "e1": { "p": { "s": 2, "a": true, "t": ["x", 1, null], "n": { "free": 1 }, "m": 3.5 } },
            "e2": { "p": { "t": "y" } }
        } }
    }));
    assert_eq!(code(&g), None);
}

#[test]
fn validation_a_graph_without_annotations_is_untouched() {
    assert_eq!(code(&graph(&json!({}))), None);
}

#[test]
fn validation_unsupported_document_schema() {
    let mut doc = document(&declared("p", &json!({})), &json!({}));
    doc.schema = "annotation/9".into();
    assert_eq!(merge_code(graph(&json!({})), &[doc]), Code::UnsupportedSchema);
}

///// MERGE /////

fn risk() -> Document {
    document(
        &declared("risk", &json!({ "score": "max" })),
        &json!({ "graph": { "owner": "a" }, "nodes": { "e1": { "score": 4 }, "u1": { "score": 1 } } }),
    )
}

fn tags() -> Document {
    document(
        &declared("tags", &json!({ "labels": "set" })),
        &json!({ "nodes": { "e2": { "labels": ["x"] } }, "errors": [{ "namespace": "tags", "kind": "timeout", "message": "slow" }] }),
    )
}

#[test]
fn merge_places_declarations_values_and_errors() {
    let out = merged(graph(&json!({})), &[risk(), tags()]);
    let value = as_json(&out);
    assert_eq!(value["namespaces"][0]["name"], "risk");
    assert_eq!(value["namespaces"][1]["name"], "tags");
    assert_eq!(value["annotations"]["graph"], json!({ "risk": { "owner": "a" } }));
    assert_eq!(value["annotations"]["nodes"]["e1"], json!({ "risk": { "score": 4 } }));
    assert_eq!(
        value["annotations"]["nodes"]["e2"],
        json!({ "tags": { "labels": ["x"] } })
    );
    assert_eq!(value["annotationErrors"][0]["kind"], "timeout");
    assert_eq!(code(&out), None);
}

#[test]
fn merge_is_independent_of_document_order() {
    let a = as_json(&merged(graph(&json!({})), &[risk(), tags()]));
    let b = as_json(&merged(graph(&json!({})), &[tags(), risk()]));
    assert_eq!(serde_json::to_string(&a).unwrap(), serde_json::to_string(&b).unwrap());
}

#[test]
fn merge_is_the_same_in_two_steps_or_one() {
    let once = merged(graph(&json!({})), &[risk(), tags()]);
    let twice = merged(merged(graph(&json!({})), &[tags()]), &[risk()]);
    assert_eq!(as_json(&once), as_json(&twice));
}

#[test]
fn merge_refuses_a_namespace_the_graph_already_has() {
    let base = merged(graph(&json!({})), &[risk()]);
    assert_eq!(merge_code(base, &[risk()]), Code::DuplicateNamespace);
}

#[test]
fn merge_refuses_two_documents_of_one_namespace() {
    assert_eq!(
        merge_code(graph(&json!({})), &[risk(), risk()]),
        Code::DuplicateNamespace
    );
}

#[test]
fn merge_refuses_a_digest_that_does_not_match() {
    let mut doc = risk();
    doc.digest = Some("0".repeat(64));
    assert_eq!(merge_code(graph(&json!({})), &[doc]), Code::DigestMismatch);
}

#[test]
fn merge_accepts_the_digest_of_the_graph_it_annotated() {
    let base = graph(&json!({}));
    let mut doc = risk();
    doc.digest = Some(egraph_core::digest(&base));
    assert_eq!(code(&merged(base, &[doc])), None);
}

#[test]
fn merge_refuses_values_the_namespace_cannot_roll_up_and_unknown_nodes() {
    let bad = document(
        &declared("p", &json!({ "k": "sum" })),
        &json!({ "nodes": { "e1": { "k": "text" } } }),
    );
    let ghost = document(&declared("q", &json!({})), &json!({ "nodes": { "ghost": { "k": 1 } } }));
    assert_eq!(merge_code(graph(&json!({})), &[bad]), Code::InvalidRollup);
    assert_eq!(merge_code(graph(&json!({})), &[ghost]), Code::UnknownAnnotationNode);
}

///// DIGEST /////

#[test]
fn digest_ignores_annotations_namespaces_and_errors() {
    let base = graph(&json!({}));
    let annotated = merged(base.clone(), &[risk(), tags()]);
    assert_eq!(egraph_core::digest(&base), egraph_core::digest(&annotated));
    assert_eq!(egraph_core::digest(&base).len(), 64);
}

#[test]
fn digest_changes_with_any_other_part_of_the_graph() {
    let base = graph(&json!({}));
    let renamed: Graph = {
        let mut value = as_json(&base);
        value["nodes"][0]["name"] = json!("other");
        serde_json::from_value(value).unwrap()
    };
    assert_ne!(egraph_core::digest(&base), egraph_core::digest(&renamed));
}

#[test]
fn digest_does_not_depend_on_the_key_order_of_props() {
    let with = |props: &str| {
        let text = format!(
            r#"{{"schema":"graph/0.1","nodes":[{{"id":"c","label":"C","name":"c","props":{props}}}],"edges":[]}}"#
        );
        serde_json::from_str::<Graph>(&text).unwrap()
    };
    assert_eq!(
        egraph_core::digest(&with(r#"{"a":1,"b":{"x":1,"y":2}}"#)),
        egraph_core::digest(&with(r#"{"b":{"y":2,"x":1},"a":1}"#))
    );
}

///// PROJECTION /////

fn rolled() -> Graph {
    let rollup = json!({ "n": "sum", "lo": "min", "hi": "max", "f": "all", "g": "any", "t": "set", "w": "count" });
    graph(&json!({
        "namespaces": [declared("p", &rollup)],
        "annotations": {
            "graph": { "p": { "title": "whole" } },
            "nodes": {
                "e1": { "p": { "n": 2, "lo": 2, "hi": 2, "f": true, "g": false, "t": ["x"], "w": "a" } },
                "e2": { "p": { "n": 5, "lo": 5, "hi": 5, "f": false, "g": false, "t": ["y", "x"], "w": "b" } },
                "u1": { "p": { "n": 1, "lo": 1, "hi": 1 } },
                "u2": { "p": { "n": 10, "lo": 10, "hi": 10 } }
            }
        }
    }))
}

fn rollup_of(projection: &Projection, role: &str, index: usize) -> Value {
    let item = match role {
        "container" => as_json(&projection.containers[index]),
        _ => as_json(&projection.units[index]),
    };
    item["rollup"].clone()
}

#[test]
fn projection_rolls_up_every_aggregation_over_the_subtree() {
    let p = project(&rolled(), &Cut::default());
    assert_eq!(p.containers[0].id, "c");
    assert_eq!(
        rollup_of(&p, "container", 0),
        json!({ "p": { "n": 18, "lo": 1, "hi": 10, "f": false, "g": false, "t": ["x", "y"], "w": 2 } })
    );
    assert_eq!(p.containers[1].id, "d");
    assert_eq!(
        rollup_of(&p, "container", 1),
        json!({ "p": { "n": 15, "lo": 5, "hi": 10, "f": false, "g": false, "t": ["x", "y"], "w": 1 } })
    );
}

#[test]
fn projection_unit_rollup_includes_itself_and_its_elements() {
    let p = project(&rolled(), &Cut::default());
    let at = |id: &str| p.units.iter().position(|u| u.id == id).unwrap();
    assert_eq!(
        rollup_of(&p, "unit", at("u1")),
        json!({ "p": { "n": 3, "lo": 1, "hi": 2, "f": true, "g": false, "t": ["x"], "w": 1 } })
    );
}

#[test]
fn projection_own_annotations_sit_on_each_level_and_rollup_not_on_elements() {
    let p = project(&rolled(), &Cut::default());
    let element = as_json(&p.elements[0]);
    assert!(element.get("rollup").is_none());
    assert_eq!(element["annotations"]["p"]["n"], json!(2));
    let unit = as_json(&p.units.iter().find(|u| u.id == "u1").unwrap());
    assert_eq!(unit["annotations"], json!({ "p": { "n": 1, "lo": 1, "hi": 1 } }));
    let container = as_json(&p.containers[0]);
    assert!(container.get("annotations").is_none());
}

#[test]
fn projection_rollup_counts_folded_content() {
    let cut: Cut = serde_json::from_value(json!({ "collapsed": ["c"] })).unwrap();
    let p = project(&rolled(), &cut);
    assert_eq!(p.containers.len(), 1);
    assert_eq!(rollup_of(&p, "container", 0)["p"]["n"], json!(18));
}

#[test]
fn projection_carries_namespaces_graph_annotations_and_errors() {
    let out = merged(graph(&json!({})), &[risk(), tags()]);
    let value = as_json(&project(&out, &Cut::default()));
    assert_eq!(value["namespaces"].as_array().unwrap().len(), 2);
    assert_eq!(value["annotations"], json!({ "risk": { "owner": "a" } }));
    assert_eq!(value["annotationErrors"][0]["message"], "slow");
}

#[test]
fn projection_without_annotations_has_none_of_the_new_fields() {
    let value = as_json(&project(&graph(&json!({})), &Cut::default()));
    for key in ["namespaces", "annotations", "annotationErrors"] {
        assert!(value.get(key).is_none(), "{key}");
    }
    ["containers", "units", "elements"]
        .iter()
        .flat_map(|key| value[key].as_array().unwrap())
        .for_each(|item| {
            assert!(item.get("annotations").is_none());
            assert!(item.get("rollup").is_none());
        });
}

#[test]
fn projection_is_the_same_whatever_the_order_of_the_annotation_maps() {
    let a = graph(&json!({
        "namespaces": [declared("b", &json!({ "k": "sum" })), declared("a", &json!({ "k": "sum" }))],
        "annotations": { "nodes": { "e2": { "b": { "k": 1 }, "a": { "k": 2 } }, "e1": { "a": { "k": 3 } } } }
    }));
    let b = graph(&json!({
        "namespaces": [declared("a", &json!({ "k": "sum" })), declared("b", &json!({ "k": "sum" }))],
        "annotations": { "nodes": { "e1": { "a": { "k": 3 } }, "e2": { "a": { "k": 2 }, "b": { "k": 1 } } } }
    }));
    let text = |g: &Graph| serde_json::to_string(&project(g, &Cut::default())).unwrap();
    assert_eq!(text(&a), text(&b));
}

#[test]
fn projection_without_preload_carries_no_extrinsic_layer() {
    let out = merged(graph(&json!({})), &[risk(), tags()]);
    let value = as_json(&egraph_core::project(&out, &view_with(&json!([])), &Cut::default()).unwrap());
    assert!(value.get("namespaces").is_none());
    assert!(value.get("annotations").is_none());
    assert_eq!(value["annotationErrors"][0]["message"], "slow");
    let all = |role: &str| value[role].as_array().unwrap().clone();
    assert!(
        ["containers", "units", "elements"]
            .iter()
            .flat_map(|role| all(role))
            .all(|item| item.get("annotations").is_none() && item.get("rollup").is_none())
    );
}

#[test]
fn projection_preloads_only_the_named_namespaces() {
    let out = merged(rolled(), &[risk()]);
    let value = as_json(&egraph_core::project(&out, &view_with(&json!(["risk"])), &Cut::default()).unwrap());
    let names: Vec<_> = value["namespaces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].clone())
        .collect();
    assert_eq!(names, vec![json!("risk")]);
    assert!(value["containers"][0]["rollup"].get("p").is_none());
}
