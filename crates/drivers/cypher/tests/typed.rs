//! The engines loaded with real labels and types: `(:Module)-[:IMPORTS]->(:Module)`, read back unchanged, algorithms
//! on top. Ladybug runs by default; the servers behind `make drivers-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_cypher::error::Error;
use egraph_cypher::flat;
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::{Algorithm, Dialect, Engine, Output, Params, Value};
use egraph_cypher::provider::Provider;
use egraph_naming::{Mode, NamingError, Scope};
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

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

fn scoped(name: &str) -> Mapping {
    Mapping {
        scope: Some(scope(name)),
        ..Mapping::default()
    }
}

fn mapping(mode: Mode, prefix: Option<&str>) -> Mapping {
    Mapping {
        mode,
        prefix: prefix.map(str::to_owned),
        scope: Some(scope("alpha")),
    }
}

/// The user's own reset of a server store: a typed ingest never does this for them.
async fn emptied(provider: Provider) -> Provider {
    match provider.engine() {
        Engine::Ladybug => {}
        Engine::Neo4j | Engine::Memgraph => {
            provider.query("MATCH (n) DETACH DELETE n").await.unwrap();
        }
    }
    provider
}

async fn loaded(engine: Engine, dialect: Dialect, mapping: Mapping, graph: &Graph) -> Provider {
    let provider = emptied(Provider::open(engine, dialect, 2, mapping).await.unwrap()).await;
    provider.load(graph).await.unwrap();
    provider
}

/// What the user keeps in the store beside what is imported: statements to put it there, and what must still read
/// back from it, as `(statement, expected)` pairs whose rows are one `value` column.
struct Foreign {
    seed: &'static [&'static str],
    checks: &'static [(&'static str, &'static [&'static str])],
}

/// Two `Module` nodes of the user's own, ids as in the fixture, joined by an `IMPORTS` edge, no marker and no scope.
const SERVER_FOREIGN: Foreign = Foreign {
    seed: &["CREATE (:Module {id: 'm1'})-[:IMPORTS {label: 'user'}]->(:Module {id: 'm2'})"],
    checks: &[
        (
            "MATCH (n:Module) WHERE n.scope IS NULL RETURN n.id AS value",
            &["m1", "m2"],
        ),
        (
            "MATCH (a:Module)-[:IMPORTS]->(b:Module) WHERE a.scope IS NULL AND b.scope IS NULL \
             RETURN a.id + '>' + b.id AS value",
            &["m1>m2"],
        ),
    ],
};

/// Ladybug tables are per label and fixed: the user's own are other labels, shared by nothing of the importer's.
const LADYBUG_FOREIGN: Foreign = Foreign {
    seed: &[
        "CREATE NODE TABLE Person(name STRING, PRIMARY KEY(name))",
        "CREATE REL TABLE KNOWS(FROM Person TO Person)",
        "CREATE (:Person {name: 'ann'})",
        "CREATE (:Person {name: 'bob'})",
        "MATCH (a:Person {name: 'ann'}), (b:Person {name: 'bob'}) CREATE (a)-[:KNOWS]->(b)",
    ],
    checks: &[
        ("MATCH (n:Person) RETURN n.name AS value", &["ann", "bob"]),
        (
            "MATCH (a:Person)-[:KNOWS]->(b:Person) RETURN a.name + '>' + b.name AS value",
            &["ann>bob"],
        ),
    ],
};

fn strings(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

async fn foreign_intact(provider: &Provider, foreign: &Foreign, when: &str) {
    for (statement, expected) in foreign.checks {
        assert_eq!(
            provider.query(statement).await.unwrap(),
            strings(expected),
            "{when}: {statement}"
        );
    }
}

/// The graph of scope B: the typed fixture with one edge fewer, ids shared with scope A's on purpose.
fn beta() -> Graph {
    let mut graph = typed();
    graph.edges.truncate(1);
    graph
}

/// A second, different graph for scope A: a node of A's first graph is gone, one is new.
fn alpha_again() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            {"id": "m1", "label": "Module", "name": "m1"},
            {"id": "z", "label": "Module", "name": "z"},
            {"id": "w", "label": "Widget", "name": "w"}
        ],
        "edges": [{"from": "m1", "to": "z", "label": "imports", "weight": 1.0}]
    }))
    .unwrap()
}

async fn scopes_replace_only_their_own(engine: Engine, dialect: Dialect, foreign: &Foreign) {
    let alpha = emptied(Provider::open(engine, dialect, 2, scoped("alpha")).await.unwrap()).await;
    let beta_scope = alpha.scoped(scope("beta"));
    for statement in foreign.seed {
        alpha.query(statement).await.unwrap();
    }

    alpha.load(&typed()).await.unwrap();
    beta_scope.load(&beta()).await.unwrap();
    foreign_intact(&alpha, foreign, "after both ingests").await;
    assert_eq!(alpha.read().await.unwrap(), flat::canon(&typed()).unwrap());
    assert_eq!(beta_scope.read().await.unwrap(), flat::canon(&beta()).unwrap());

    alpha.load(&alpha_again()).await.unwrap();
    foreign_intact(&alpha, foreign, "after A is ingested again").await;
    assert_eq!(alpha.read().await.unwrap(), flat::canon(&alpha_again()).unwrap());
    assert_eq!(beta_scope.read().await.unwrap(), flat::canon(&beta()).unwrap());
    assert_eq!(
        alpha.linked("Module", "imports", "Module").await.unwrap(),
        pairs(&[("m1", "z")])
    );
    assert_eq!(
        beta_scope.linked("Module", "imports", "Module").await.unwrap(),
        pairs(&[("m1", "m2")])
    );
}

async fn typed_needs_a_scope(engine: Engine) {
    let provider = Provider::open(engine, Dialect::Cypher, 1, Mapping::default())
        .await
        .unwrap();
    assert!(matches!(provider.load(&typed()).await, Err(Error::NoScope)));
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
    let provider = loaded(engine, dialect, scoped("alpha"), &fixture()).await;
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
    let provider = loaded(engine, Dialect::Cypher, scoped("alpha"), &fixture()).await;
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
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 1, scoped("alpha"))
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
async fn ladybug_typed_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(Engine::Ladybug, Dialect::Cypher, &LADYBUG_FOREIGN).await;
}

#[tokio::test]
async fn ladybug_typed_needs_a_scope() {
    typed_needs_a_scope(Engine::Ladybug).await;
}

#[tokio::test]
async fn ladybug_typed_refuses_a_label_named_as_the_marker() {
    let graph: Graph = serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [{"id": "a", "label": "e-graph", "name": "a"}],
        "edges": []
    }))
    .unwrap();
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 1, scoped("alpha"))
        .await
        .unwrap();
    assert!(matches!(provider.load(&graph).await, Err(Error::Reserved(_))));
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(Engine::Neo4j, Dialect::Cypher, &SERVER_FOREIGN).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_gql_typed_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(Engine::Neo4j, Dialect::Gql, &SERVER_FOREIGN).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_typed_needs_a_scope() {
    typed_needs_a_scope(Engine::Neo4j).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(Engine::Memgraph, Dialect::Cypher, &SERVER_FOREIGN).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_typed_needs_a_scope() {
    typed_needs_a_scope(Engine::Memgraph).await;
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
    let provider = loaded(Engine::Neo4j, Dialect::Cypher, scoped("alpha"), &fixture()).await;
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
    let provider = loaded(Engine::Memgraph, Dialect::Cypher, scoped("alpha"), &fixture()).await;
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
