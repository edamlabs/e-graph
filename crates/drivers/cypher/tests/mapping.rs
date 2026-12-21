//! How a graph is cut into what a typed store takes: nodes by label, edges by type and the labels at their ends.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_cypher::bank::neo4j::Neo4jStatement;
use egraph_cypher::bank::typed::Slot;
use egraph_cypher::error::Error;
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::Dialect;
use egraph_naming::{Kind, Mode, NamingError};
use serde_json::json;

fn typed_fixture() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn mapped(prefix: Option<&str>) -> Mapping {
    Mapping {
        mode: Mode::Typed,
        prefix: prefix.map(str::to_owned),
        scope: None,
    }
}

#[test]
fn the_plan_groups_nodes_by_label() {
    let plan = mapped(None).plan(&typed_fixture()).unwrap();
    let groups: Vec<_> = plan
        .nodes
        .iter()
        .map(|group| (group.label.as_str(), group.rows.len()))
        .collect();
    assert_eq!(groups, [("DataClass", 1), ("File", 2), ("Function", 2), ("Module", 2)]);
}

#[test]
fn the_plan_groups_edges_by_type_and_the_labels_at_their_ends() {
    let plan = mapped(None).plan(&typed_fixture()).unwrap();
    let groups: Vec<_> = plan
        .edges
        .iter()
        .map(|group| {
            (
                group.kind.as_str(),
                group.from.as_str(),
                group.to.as_str(),
                group.rows.len(),
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            ("CALLS", "Function", "Function", 3),
            ("DEFINED_IN", "DataClass", "File", 1),
            ("DEFINED_IN", "Function", "DataClass", 1),
            ("IMPORTS", "File", "Module", 1),
            ("IMPORTS", "Module", "Module", 2),
        ]
    );
}

#[test]
fn a_prefix_names_every_group() {
    let plan = mapped(Some("code")).plan(&typed_fixture()).unwrap();
    assert!(plan.nodes.iter().all(|group| group.label.as_str().starts_with("Code")));
    assert!(plan.edges.iter().all(|group| group.kind.as_str().starts_with("CODE_")));
}

#[test]
fn two_labels_with_one_name_are_refused_before_anything_is_written() {
    let graph: Graph = serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            {"id": "a", "label": "my-label", "name": "a"},
            {"id": "b", "label": "my_label", "name": "b"}
        ],
        "edges": []
    }))
    .unwrap();
    let error = mapped(None).plan(&graph).unwrap_err();
    assert!(
        matches!(
            &error,
            Error::Naming(NamingError::Collision { kind: Kind::Node, name, labels })
                if name == "MyLabel" && labels == &["my-label", "my_label"]
        ),
        "{error}"
    );
}

#[test]
fn an_edge_to_a_node_the_graph_lacks_is_refused() {
    let graph: Graph = serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [{"id": "a", "label": "A", "name": "a"}],
        "edges": [{"from": "a", "to": "ghost", "label": "x"}]
    }))
    .unwrap();
    assert!(matches!(
        mapped(None).plan(&graph).unwrap_err(),
        Error::Dangling(id) if id == "ghost"
    ));
}

#[test]
fn a_statement_takes_its_identifiers_from_the_plan_only() {
    let plan = mapped(None).plan(&typed_fixture()).unwrap();
    let group = &plan.edges[0];
    let text = Neo4jStatement::LoadEdgesTyped.bound(
        Dialect::Cypher,
        &[
            (Slot::From, &group.from),
            (Slot::To, &group.to),
            (Slot::Type, &group.kind),
        ],
    );
    assert_eq!(
        text,
        "UNWIND $rows AS r MATCH (a:EGraph:`Function` {scope: $scope, id: r.from}), (b:EGraph:`Function` {scope: $scope, id: r.to}) \
         CREATE (a)-[:`CALLS` {label: r.label, weight: r.weight, props: r.props}]->(b)"
    );
}

#[test]
fn the_flat_mapping_has_no_plan_to_make() {
    let flat = Mapping::new(Mode::Flat);
    assert_eq!(flat.mode, Mode::Flat);
    assert!(matches!(flat.plan(&typed_fixture()), Err(Error::Flat)));
}
