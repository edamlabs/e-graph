//! The five retrieval questions over a typed, scoped ingest, each answered by the engine and checked against the graph
//! in process. Ladybug runs by default; the servers behind `make drivers-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_cypher::error::Error;
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::{Dialect, Engine};
use egraph_cypher::provider::Provider;
use egraph_naming::Scope;
use egraph_naming::retrieve::{Direction, Hops, Reference, Retrieve, Shape};
use serde_json::json;

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A second scope's graph: shares ids and labels with the first, answers differently.
fn other() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            {"id": "m1", "label": "Module", "name": "other"},
            {"id": "z", "label": "Module", "name": "z"},
            {"id": "f1", "label": "Function", "name": "elsewhere"},
            {"id": "w", "label": "Widget", "name": "tab\there \"q\" \\ back\r\nline"}
        ],
        "edges": [
            {"from": "m1", "to": "z", "label": "imports", "weight": 1.0},
            {"from": "z", "to": "f1", "label": "calls", "weight": 1.0},
            {"from": "z", "to": "w", "label": "contains", "weight": 1.0}
        ]
    }))
    .unwrap()
}

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

fn scoped(name: &str) -> Mapping {
    Mapping {
        scope: Some(scope(name)),
        ..Mapping::default()
    }
}

async fn loaded(engine: Engine, dialect: Dialect, name: &str, graph: &Graph) -> Provider {
    let provider = Provider::open(engine, dialect, 2, scoped(name)).await.unwrap();
    provider.load(graph).await.unwrap();
    provider
}

fn lookup(id: &str) -> Retrieve {
    Retrieve::Lookup { id: id.to_owned() }
}

fn neighbours(id: &str, direction: Direction, kind: Option<&str>) -> Retrieve {
    Retrieve::Neighbours {
        id: id.to_owned(),
        direction,
        kind: kind.map(str::to_owned),
    }
}

fn pattern(from: &str, kind: &str, to: &str, name: Option<&str>) -> Retrieve {
    Retrieve::Pattern {
        from: from.to_owned(),
        kind: kind.to_owned(),
        to: to.to_owned(),
        name: name.map(str::to_owned),
    }
}

fn path(from: &str, to: &str) -> Retrieve {
    Retrieve::Path {
        from: from.to_owned(),
        to: to.to_owned(),
    }
}

fn subgraph(id: &str, hops: u8, direction: Direction) -> Retrieve {
    Retrieve::Subgraph {
        id: id.to_owned(),
        hops: Hops::new(hops).unwrap(),
        direction,
    }
}

/// What the fixtures' quirks ask for: a quote, a backslash and a line break in a name, an empty name, a slash and an umlaut in an id,
/// a label that is not an identifier, a type with two edges between the same ends, a label and an id the store lacks.
fn cases() -> Vec<Retrieve> {
    vec![
        lookup("m1"),
        lookup("a/ü.rs"),
        lookup("f2"),
        lookup("nope"),
        neighbours("m2", Direction::Out, None),
        neighbours("m2", Direction::In, None),
        neighbours("m2", Direction::Both, Some("imports")),
        neighbours("f1", Direction::Out, Some("calls")),
        neighbours("f1", Direction::Both, None),
        neighbours("f1", Direction::Out, Some("no such type")),
        neighbours("nope", Direction::Both, None),
        pattern("Module", "imports", "Module", Some("core \"quoted\"")),
        pattern("Module", "imports", "Module", Some("util")),
        pattern("File", "imports", "Module", None),
        pattern("Function", "calls", "Function", Some("")),
        pattern("data-class", "defined in", "File", Some("b.rs")),
        pattern("Function", "defined in", "data-class", None),
        pattern("Module", "imports", "Module", Some("absent")),
        pattern("Module", "contains", "Widget", Some("tab\there \"q\" \\ back\r\nline")),
        pattern("No Such Label", "imports", "Module", None),
        pattern("Module", "no such type", "Module", None),
        path("f1", "b.rs"),
        path("f2", "b.rs"),
        path("m1", "m1"),
        path("a/ü.rs", "m1"),
        path("b.rs", "f1"),
        path("f1", "nope"),
        path("nope", "f1"),
        subgraph("f1", 1, Direction::Both),
        subgraph("f1", 2, Direction::Out),
        subgraph("m2", 3, Direction::In),
        subgraph("b.rs", 3, Direction::Both),
        subgraph("a/ü.rs", 1, Direction::Out),
        subgraph("nope", 2, Direction::Both),
    ]
}

async fn answers_equal_the_oracle(provider: &Provider, graph: &Graph) {
    let oracle = Reference::of(graph);
    let sampled = Shape::ALL.into_iter().flat_map(|shape| oracle.sample(11, shape, 25));
    for request in cases().into_iter().chain(sampled) {
        let answer = provider.retrieve(&request).await.unwrap();
        assert!(
            oracle.agrees(&request, &answer),
            "{request:?}\n  engine: {answer:?}\n  oracle: {:?}",
            oracle.answer(&request)
        );
    }
}

async fn retrieval_matches_the_oracle(engine: Engine, dialect: Dialect) {
    answers_equal_the_oracle(&loaded(engine, dialect, "retrieve", &typed()).await, &typed()).await;
}

/// Two scopes in one store, ids and labels shared: each answers from its own data and never the other's.
async fn retrieval_stays_in_its_scope(engine: Engine, dialect: Dialect) {
    let alpha = loaded(engine, dialect, "retrieve", &typed()).await;
    let beta = alpha.scoped(scope("retrieve-other"));
    beta.load(&other()).await.unwrap();
    answers_equal_the_oracle(&alpha, &typed()).await;
    answers_equal_the_oracle(&beta, &other()).await;
}

async fn retrieval_needs_a_scope_and_a_typed_mapping(engine: Engine) {
    let flat = Provider::open(engine, Dialect::Cypher, 1, Mapping::new(egraph_naming::Mode::Flat))
        .await
        .unwrap();
    assert!(matches!(flat.retrieve(&lookup("m1")).await, Err(Error::Flat)));
    let unscoped = Provider::open(engine, Dialect::Cypher, 1, Mapping::default())
        .await
        .unwrap();
    assert!(matches!(unscoped.retrieve(&lookup("m1")).await, Err(Error::NoScope)));
}

async fn retrieval_refuses_a_label_with_no_name(engine: Engine) {
    let provider = loaded(engine, Dialect::Cypher, "retrieve", &typed()).await;
    let unnameable = pattern("ü", "imports", "Module", None);
    assert!(matches!(provider.retrieve(&unnameable).await, Err(Error::Naming(_))));
}

#[tokio::test]
async fn ladybug_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Ladybug, Dialect::Cypher).await;
}

#[tokio::test]
async fn ladybug_retrieval_stays_in_its_scope() {
    retrieval_stays_in_its_scope(Engine::Ladybug, Dialect::Cypher).await;
}

#[tokio::test]
async fn ladybug_retrieval_needs_a_scope_and_a_typed_mapping() {
    retrieval_needs_a_scope_and_a_typed_mapping(Engine::Ladybug).await;
}

#[tokio::test]
async fn ladybug_retrieval_refuses_a_label_with_no_name() {
    retrieval_refuses_a_label_with_no_name(Engine::Ladybug).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Neo4j, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_gql_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Neo4j, Dialect::Gql).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_retrieval_stays_in_its_scope() {
    retrieval_stays_in_its_scope(Engine::Neo4j, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_retrieval_needs_a_scope_and_a_typed_mapping() {
    retrieval_needs_a_scope_and_a_typed_mapping(Engine::Neo4j).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Memgraph, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_retrieval_stays_in_its_scope() {
    retrieval_stays_in_its_scope(Engine::Memgraph, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_retrieval_refuses_a_label_with_no_name() {
    retrieval_refuses_a_label_with_no_name(Engine::Memgraph).await;
}
