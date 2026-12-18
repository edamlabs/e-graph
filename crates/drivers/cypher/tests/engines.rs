//! The engines against the fixture graph, flat as the bench loads it: Ladybug runs by default, the servers behind
//! `make drivers-test`. `typed.rs` holds the same engines loaded with real labels and types.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_cypher::arm::{self, Args};
use egraph_cypher::error::Error;
use egraph_cypher::flat;
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::{Algorithm, Dialect, Engine, Output, Params, Value};
use egraph_cypher::provider::Provider;
use egraph_naming::Mode;
use serde_json::{Value as Json, json};

fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/resources")
}

fn fixture() -> Graph {
    serde_json::from_str(&std::fs::read_to_string(resources().join("graph.json")).unwrap()).unwrap()
}

fn dag() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": (["a", "b", "c", "d"].map(|id| json!({"id": id, "label": "Step", "name": id}))),
        "edges": ([["a", "b"], ["a", "c"], ["b", "d"], ["c", "d"]]
            .map(|[from, to]| json!({"from": from, "to": to, "label": "next"})))
    }))
    .unwrap()
}

fn from(source: &str) -> Params {
    Params {
        source: Some(source.to_owned()),
        threads: 2,
        ..Params::default()
    }
}

fn groups(output: &Output) -> BTreeSet<BTreeSet<String>> {
    let mut by_value: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (id, value) in output {
        by_value.entry(value.to_string()).or_default().insert(id.clone());
    }
    by_value.into_values().collect()
}

fn partition(members: &[&[&str]]) -> BTreeSet<BTreeSet<String>> {
    members
        .iter()
        .map(|group| group.iter().map(|id| (*id).to_owned()).collect())
        .collect()
}

fn scc_partition() -> BTreeSet<BTreeSet<String>> {
    partition(&[&["f1", "f2", "f3"], &["f4", "f5"], &["f6"], &["m"], &["x"]])
}

fn wcc_partition() -> BTreeSet<BTreeSet<String>> {
    partition(&[&["f1", "f2", "f3", "f4", "f5"], &["f6"], &["m"], &["x"]])
}

async fn loaded(engine: Engine, dialect: Dialect, graph: &Graph) -> Provider {
    let provider = Provider::open(engine, dialect, 2, Mapping::new(Mode::Flat))
        .await
        .unwrap();
    provider.load(graph).await.unwrap();
    provider
}

async fn read_back_equals(engine: Engine, dialect: Dialect) {
    let original = fixture();
    let provider = loaded(engine, dialect, &original).await;
    assert_eq!(provider.read().await.unwrap(), flat::canon(&original).unwrap());
}

async fn components_agree(engine: Engine, dialect: Dialect) {
    let provider = loaded(engine, dialect, &fixture()).await;
    let scc = provider
        .run(
            Algorithm::Scc,
            &Params {
                threads: 2,
                ..Params::default()
            },
        )
        .await
        .unwrap();
    let wcc = provider
        .run(
            Algorithm::Wcc,
            &Params {
                threads: 2,
                ..Params::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(groups(&scc.output), scc_partition());
    assert_eq!(groups(&wcc.output), wcc_partition());
}

async fn traversals_agree(engine: Engine) {
    let provider = loaded(engine, Dialect::Cypher, &fixture()).await;
    let bfs = provider.run(Algorithm::Bfs, &from("f1")).await.unwrap().output;
    let depths: Vec<_> = ["f1", "f2", "f3", "f4", "f5"].iter().map(|id| bfs[*id]).collect();
    assert_eq!(depths, [0, 1, 2, 3, 4].map(Value::Int));
    assert!(!bfs.contains_key("f6"));
    let sssp = provider.run(Algorithm::Sssp, &from("f1")).await.unwrap().output;
    let costs: Vec<_> = ["f1", "f2", "f3", "f4", "f5"].iter().map(|id| sssp[*id]).collect();
    assert_eq!(costs, [0.0, 2.0, 2.5, 5.5, 6.5].map(Value::Real));
}

async fn arm_writes(engine: Engine, algorithm: Algorithm) -> (PathBuf, Json) {
    let out = std::env::temp_dir().join(format!("egraph-arm-{}-{engine}-{algorithm}", std::process::id()));
    let args = Args {
        engine,
        dataset: resources().join("tiny"),
        algorithm,
        out: out.clone(),
        threads: 2,
        dialect: Dialect::Cypher,
        mode: Mode::Flat,
        scope: None,
    };
    arm::run(&args).await.unwrap();
    let result = serde_json::from_str(&std::fs::read_to_string(out.join("result.json")).unwrap()).unwrap();
    (out, result)
}

fn valid_result(result: &Json, engine: Engine, algorithm: Algorithm) {
    assert_eq!(result["schema"], "bench/1");
    assert_eq!(result["engine"], engine.name());
    assert_eq!(result["algorithm"], algorithm.name());
    assert_eq!(result["dataset"], "tiny");
    assert_eq!(result["threads"], 2);
    for key in ["load_ms", "project_ms", "algorithm_ms"] {
        assert!(result[key].is_f64(), "{key}");
    }
    assert!(result["version"].as_str().is_some_and(|version| !version.is_empty()));
    assert!(result.get("rss_kb").is_some());
}

async fn arm_valid(engine: Engine) {
    let (out, result) = arm_writes(engine, Algorithm::Bfs).await;
    valid_result(&result, engine, Algorithm::Bfs);
    assert_eq!(result["output"], "output.tsv");
    let tsv = std::fs::read_to_string(out.join("output.tsv")).unwrap();
    assert_eq!(tsv, "1\t0\n2\t1\n3\t2\n4\t3\n5\t4\n6\t9223372036854775807\n");
    std::fs::remove_dir_all(out).unwrap();
}

#[tokio::test]
async fn ladybug_round_trip_reads_back_the_graph() {
    read_back_equals(Engine::Ladybug, Dialect::Cypher).await;
}

#[tokio::test]
async fn ladybug_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Ladybug).await;
}

#[tokio::test]
async fn ladybug_algorithms_beyond_traversals_are_unsupported() {
    let provider = loaded(Engine::Ladybug, Dialect::Cypher, &fixture()).await;
    let error = provider.run(Algorithm::Scc, &Params::default()).await.unwrap_err();
    assert!(
        matches!(
            error,
            Error::Unsupported {
                engine: Engine::Ladybug,
                algorithm: Algorithm::Scc,
                ..
            }
        ),
        "{error}"
    );
}

#[tokio::test]
async fn ladybug_arm_writes_a_valid_result() {
    arm_valid(Engine::Ladybug).await;
}

#[tokio::test]
async fn ladybug_arm_lists_an_unreached_vertex_at_an_infinite_distance() {
    let (out, _) = arm_writes(Engine::Ladybug, Algorithm::Sssp).await;
    let tsv = std::fs::read_to_string(out.join("output.tsv")).unwrap();
    assert_eq!(tsv.lines().last(), Some("6\tinf"));
    assert_eq!(tsv.lines().count(), 6, "every vertex of the dataset");
    std::fs::remove_dir_all(out).unwrap();
}

#[tokio::test]
async fn ladybug_arm_marks_an_unsupported_algorithm() {
    let (out, result) = arm_writes(Engine::Ladybug, Algorithm::Wcc).await;
    assert_eq!(result["unsupported"], true);
    assert!(result.get("output").is_none());
    assert!(!out.join("output.tsv").exists());
    std::fs::remove_dir_all(out).unwrap();
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_round_trip_reads_back_the_graph() {
    read_back_equals(Engine::Neo4j, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_gql_round_trip_reads_back_the_graph() {
    read_back_equals(Engine::Neo4j, Dialect::Gql).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_components_agree_with_the_fixture() {
    components_agree(Engine::Neo4j, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_gql_components_agree_with_the_fixture() {
    components_agree(Engine::Neo4j, Dialect::Gql).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Neo4j).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_layers_are_the_longest_path_from_a_source() {
    let provider = loaded(Engine::Neo4j, Dialect::Cypher, &dag()).await;
    let layers = provider
        .run(Algorithm::Layers, &Params::default())
        .await
        .unwrap()
        .output;
    let by_id: Vec<_> = ["a", "b", "c", "d"].iter().map(|id| layers.get(*id).copied()).collect();
    assert_eq!(
        by_id,
        [Some(0), Some(1), Some(1), Some(2)].map(|layer| layer.map(Value::Int))
    );
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_community_algorithms_cover_the_fixture() {
    let provider = loaded(Engine::Neo4j, Dialect::Cypher, &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    for algorithm in [Algorithm::Pagerank, Algorithm::Cdlp, Algorithm::Louvain, Algorithm::Lcc] {
        let run = provider.run(algorithm, &params).await.unwrap();
        assert_eq!(run.output.len(), 8, "{algorithm}");
    }
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_arm_writes_a_valid_result() {
    arm_valid(Engine::Neo4j).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_round_trip_reads_back_the_graph() {
    read_back_equals(Engine::Memgraph, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_components_agree_with_the_fixture() {
    components_agree(Engine::Memgraph, Dialect::Cypher).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_traversals_agree_with_the_fixture() {
    traversals_agree(Engine::Memgraph).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_mage_algorithms_cover_the_fixture() {
    let provider = loaded(Engine::Memgraph, Dialect::Cypher, &fixture()).await;
    let params = Params {
        threads: 2,
        ..Params::default()
    };
    for algorithm in [Algorithm::Pagerank, Algorithm::Louvain, Algorithm::Lcc] {
        let run = provider.run(algorithm, &params).await.unwrap();
        assert_eq!(run.output.len(), 8, "{algorithm}");
    }
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_arm_writes_a_valid_result() {
    arm_valid(Engine::Memgraph).await;
}
