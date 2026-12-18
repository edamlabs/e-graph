//! The engines loaded with real labels and types: `(:Module)-[:IMPORTS]->(:Module)`, read back unchanged, algorithms
//! on top. Ladybug runs by default; the servers behind `make drivers-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_core::naming::{Mode, NamingError};
use egraph_cypher::error::Error;
use egraph_cypher::flat;
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::{Algorithm, Dialect, Engine, Output, Params, Value};
use egraph_cypher::provider::Provider;
use serde_json::json;

fn resource(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn read_graph(path: &Path) -> Graph {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The driver fixture: three labels, two edge types, a trait on a node.
fn fixture() -> Graph {
    read_graph(&resource("tests/resources/graph.json"))
}

/// Four node labels (one that is not an identifier), three edge types, a type shared by two pairs of labels.
fn typed() -> Graph {
    read_graph(&resource("../../../tests/resources/drivers/typed.json"))
}

fn mapping(mode: Mode, prefix: Option<&str>) -> Mapping {
    Mapping {
        mode,
        prefix: prefix.map(str::to_owned),
    }
}

async fn loaded(engine: Engine, dialect: Dialect, mapping: Mapping, graph: &Graph) -> Provider {
    let provider = Provider::open(engine, dialect, 2, mapping).await.unwrap();
    provider.load(graph).await.unwrap();
    provider
}

fn pairs(pairs: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

async fn round_trip(engine: Engine, dialect: Dialect, mode: Mode, graph: Graph) {
    let provider = loaded(engine, dialect, mapping(mode, None), &graph).await;
    assert_eq!(provider.read().await.unwrap(), flat::canon(&graph).unwrap());
}

async fn holds_real_labels(engine: Engine, dialect: Dialect, prefix: Option<&str>) {
    let provider = loaded(engine, dialect, mapping(Mode::Typed, prefix), &typed()).await;
    let cases = [
        (("Module", "imports", "Module"), pairs(&[("m1", "m2"), ("m2", "m1")])),
        (("File", "imports", "Module"), pairs(&[("a/ü.rs", "m2")])),
        (("Function", "calls", "Function"), pairs(&[("f1", "f2"), ("f2", "f1")])),
        (("data-class", "defined in", "File"), pairs(&[("d1", "b.rs")])),
        (("Function", "defined in", "data-class"), pairs(&[("f1", "d1")])),
    ];
    for ((from, kind, to), expected) in cases {
        assert_eq!(
            provider.linked(from, kind, to).await.unwrap(),
            expected,
            "{from} {kind} {to}"
        );
    }
}

async fn flat_has_no_labels(engine: Engine) {
    let provider = loaded(engine, Dialect::Cypher, Mapping::new(Mode::Flat), &typed()).await;
    assert!(matches!(
        provider.linked("Module", "imports", "Module").await,
        Err(Error::Flat)
    ));
}

fn partition(members: &[&[&str]]) -> BTreeSet<BTreeSet<String>> {
    members
        .iter()
        .map(|group| group.iter().map(|id| (*id).to_owned()).collect())
        .collect()
}

fn groups(output: &Output) -> BTreeSet<BTreeSet<String>> {
    let mut by_value: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (id, value) in output {
        by_value.entry(value.to_string()).or_default().insert(id.clone());
    }
    by_value.into_values().collect()
}

async fn components_agree(engine: Engine, dialect: Dialect) {
    let provider = loaded(engine, dialect, Mapping::default(), &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    let scc = provider.run(Algorithm::Scc, &params).await.unwrap();
    let wcc = provider.run(Algorithm::Wcc, &params).await.unwrap();
    assert_eq!(
        groups(&scc.output),
        partition(&[&["f1", "f2", "f3"], &["f4", "f5"], &["f6"], &["m"], &["x"]])
    );
    assert_eq!(
        groups(&wcc.output),
        partition(&[&["f1", "f2", "f3", "f4", "f5"], &["f6"], &["m"], &["x"]])
    );
}

async fn traversals_agree(engine: Engine) {
    let provider = loaded(engine, Dialect::Cypher, Mapping::default(), &fixture()).await;
    let from = Params {
        source: Some("f1".to_owned()),
        threads: 2,
        ..Params::default()
    };
    let bfs = provider.run(Algorithm::Bfs, &from).await.unwrap().output;
    let depths: Vec<_> = ["f1", "f2", "f3", "f4", "f5"].iter().map(|id| bfs[*id]).collect();
    assert_eq!(depths, [0, 1, 2, 3, 4].map(Value::Int));
    assert!(!bfs.contains_key("f6"));
    let sssp = provider.run(Algorithm::Sssp, &from).await.unwrap().output;
    let costs: Vec<_> = ["f1", "f2", "f3", "f4", "f5"].iter().map(|id| sssp[*id]).collect();
    assert_eq!(costs, [0.0, 2.0, 2.5, 5.5, 6.5].map(Value::Real));
}

#[tokio::test]
async fn ladybug_typed_round_trip_reads_back_the_graph() {
    round_trip(Engine::Ladybug, Dialect::Cypher, Mode::Typed, fixture()).await;
}

#[tokio::test]
async fn ladybug_typed_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Ladybug, Dialect::Cypher, Mode::Typed, typed()).await;
}

#[tokio::test]
async fn ladybug_flat_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Ladybug, Dialect::Cypher, Mode::Flat, typed()).await;
}

#[tokio::test]
async fn ladybug_typed_holds_real_labels_and_types() {
    holds_real_labels(Engine::Ladybug, Dialect::Cypher, None).await;
}

#[tokio::test]
async fn ladybug_typed_holds_prefixed_labels_and_types() {
    holds_real_labels(Engine::Ladybug, Dialect::Cypher, Some("code")).await;
}

#[tokio::test]
async fn ladybug_flat_has_no_labels_to_ask_for() {
    flat_has_no_labels(Engine::Ladybug).await;
}

#[tokio::test]
async fn ladybug_typed_refuses_two_labels_with_one_name() {
    let graph: Graph = serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            {"id": "a", "label": "my-label", "name": "a"},
            {"id": "b", "label": "my_label", "name": "b"}
        ],
        "edges": []
    }))
    .unwrap();
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 1, Mapping::default())
        .await
        .unwrap();
    let error = provider.load(&graph).await.unwrap_err();
    assert!(matches!(error, Error::Naming(NamingError::Collision { .. })), "{error}");
}

#[tokio::test]
async fn ladybug_typed_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Ladybug).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_round_trip_reads_back_the_graph() {
    round_trip(Engine::Neo4j, Dialect::Cypher, Mode::Typed, fixture()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Neo4j, Dialect::Cypher, Mode::Typed, typed()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_gql_typed_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Neo4j, Dialect::Gql, Mode::Typed, typed()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_flat_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Neo4j, Dialect::Cypher, Mode::Flat, typed()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_holds_real_labels_and_types() {
    holds_real_labels(Engine::Neo4j, Dialect::Cypher, None).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_gql_typed_holds_prefixed_labels_and_types() {
    holds_real_labels(Engine::Neo4j, Dialect::Gql, Some("code")).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_load_replaces_a_flat_one() {
    loaded(Engine::Neo4j, Dialect::Cypher, Mapping::new(Mode::Flat), &fixture()).await;
    round_trip(Engine::Neo4j, Dialect::Cypher, Mode::Typed, typed()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_components_agree_with_the_fixture() {
    components_agree(Engine::Neo4j, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Neo4j).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_algorithms_cover_every_label() {
    let provider = loaded(Engine::Neo4j, Dialect::Cypher, Mapping::default(), &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    for algorithm in [Algorithm::Pagerank, Algorithm::Louvain] {
        assert_eq!(
            provider.run(algorithm, &params).await.unwrap().output.len(),
            8,
            "{algorithm}"
        );
    }
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_flat_has_no_labels_to_ask_for() {
    flat_has_no_labels(Engine::Neo4j).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_round_trip_reads_back_the_graph() {
    round_trip(Engine::Memgraph, Dialect::Cypher, Mode::Typed, fixture()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Memgraph, Dialect::Cypher, Mode::Typed, typed()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_flat_round_trip_reads_back_three_labels_and_two_types() {
    round_trip(Engine::Memgraph, Dialect::Cypher, Mode::Flat, typed()).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_holds_real_labels_and_types() {
    holds_real_labels(Engine::Memgraph, Dialect::Cypher, None).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_holds_prefixed_labels_and_types() {
    holds_real_labels(Engine::Memgraph, Dialect::Cypher, Some("code")).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_components_agree_with_the_fixture() {
    components_agree(Engine::Memgraph, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Memgraph).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_algorithms_cover_every_label() {
    let provider = loaded(Engine::Memgraph, Dialect::Cypher, Mapping::default(), &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    for algorithm in [Algorithm::Pagerank, Algorithm::Louvain] {
        assert_eq!(
            provider.run(algorithm, &params).await.unwrap().output.len(),
            8,
            "{algorithm}"
        );
    }
}
