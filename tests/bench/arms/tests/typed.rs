//! The engines' native algorithms over a graph loaded with real labels and types and a scope. Ladybug runs by default;
//! the servers behind `make drivers-test`. The driver's own `typed.rs` holds the ingest these run on.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arms::cypher::{Target, run as run_algorithm};
use arms::error::Error;
use arms::model::{Algorithm, Output, Params, Run, Value};
use cypher::mapping::Mapping;
use cypher::model::{Dialect, Engine};
use cypher::provider::Provider;
use kernel::model::graph::Graph;
use port::scope::Scope;

/// The driver fixture: three labels, two edge types, a trait on a node.
fn fixture() -> Graph {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../crates/drivers/cypher/tests/resources/graph.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn scoped(name: &str) -> Mapping {
    Mapping {
        scope: Some(name.parse::<Scope>().unwrap()),
        ..Mapping::default()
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

async fn loaded(engine: Engine, dialect: Dialect, mapping: Mapping, graph: &Graph) -> (Provider, Mapping) {
    let provider = emptied(Provider::open(engine, dialect, 2, mapping.clone()).await.unwrap()).await;
    provider.load(graph).await.unwrap();
    (provider, mapping)
}

async fn ran(
    (provider, mapping): &(Provider, Mapping),
    dialect: Dialect,
    algorithm: Algorithm,
    params: &Params,
) -> Result<Run, Error> {
    let target = Target {
        provider,
        mapping,
        dialect,
    };
    run_algorithm(&target, algorithm, params).await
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
    let store = loaded(engine, dialect, scoped("alpha"), &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    let scc = ran(&store, dialect, Algorithm::Scc, &params).await.unwrap();
    let wcc = ran(&store, dialect, Algorithm::Wcc, &params).await.unwrap();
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
    let store = loaded(engine, Dialect::Cypher, scoped("alpha"), &fixture()).await;
    let from = Params {
        source: Some("f1".to_owned()),
        threads: 2,
        ..Params::default()
    };
    let bfs = ran(&store, Dialect::Cypher, Algorithm::Bfs, &from)
        .await
        .unwrap()
        .output;
    let depths: Vec<_> = ["f1", "f2", "f3", "f4", "f5"].iter().map(|id| bfs[*id]).collect();
    assert_eq!(depths, [0, 1, 2, 3, 4].map(Value::Int));
    assert!(!bfs.contains_key("f6"));
    let sssp = ran(&store, Dialect::Cypher, Algorithm::Sssp, &from)
        .await
        .unwrap()
        .output;
    let costs: Vec<_> = ["f1", "f2", "f3", "f4", "f5"].iter().map(|id| sssp[*id]).collect();
    assert_eq!(costs, [0.0, 2.0, 2.5, 5.5, 6.5].map(Value::Real));
}

#[tokio::test]
async fn ladybug_typed_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Ladybug).await;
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
    let store = loaded(Engine::Neo4j, Dialect::Cypher, scoped("alpha"), &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    for algorithm in [Algorithm::Pagerank, Algorithm::Louvain] {
        assert_eq!(
            ran(&store, Dialect::Cypher, algorithm, &params)
                .await
                .unwrap()
                .output
                .len(),
            8,
            "{algorithm}"
        );
    }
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
    let store = loaded(Engine::Memgraph, Dialect::Cypher, scoped("alpha"), &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    for algorithm in [Algorithm::Pagerank, Algorithm::Louvain] {
        assert_eq!(
            ran(&store, Dialect::Cypher, algorithm, &params)
                .await
                .unwrap()
                .output
                .len(),
            8,
            "{algorithm}"
        );
    }
}
