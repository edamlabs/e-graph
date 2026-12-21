//! The contract of `port::driver::Driver` as the Cypher door meets it: one generic conformance over any driver, run on
//! each engine. Ladybug runs by default; the servers behind `make drivers-up`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::path::{Path, PathBuf};

use cypher::mapping::Mapping;
use cypher::model::{Dialect, Engine};
use cypher::provider::Provider;
use kernel::model::graph::Graph;
use port::driver::Driver;
use port::retrieve::{Reference, Retrieve};
use port::scope::Scope;

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

async fn provider(engine: Engine) -> Provider {
    let mapping = Mapping {
        scope: Some("driver".parse::<Scope>().unwrap()),
        ..Mapping::default()
    };
    Provider::open(engine, Dialect::Cypher, 2, mapping).await.unwrap()
}

/// Ingests the typed fixture through the trait alone, then asks a lookup, a path and an absent id: each answer is the
/// reference's.
async fn conforms(mut driver: impl Driver) {
    let graph = typed();
    driver.ingest(&graph).await.unwrap();
    let oracle = Reference::of(&graph);
    let requests = [
        Retrieve::Lookup { id: "m1".to_owned() },
        Retrieve::Lookup { id: "nope".to_owned() },
        Retrieve::Path {
            from: "f1".to_owned(),
            to: "b.rs".to_owned(),
        },
        Retrieve::Path {
            from: "b.rs".to_owned(),
            to: "f1".to_owned(),
        },
    ];
    for request in requests {
        let answer = driver.retrieve(&request).await.unwrap();
        assert!(
            oracle.agrees(&request, &answer),
            "{request:?}\n  driver: {answer:?}\n  oracle: {:?}",
            oracle.answer(&request)
        );
    }
}

#[tokio::test]
async fn ladybug_driver_conforms() {
    conforms(provider(Engine::Ladybug).await).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn neo4j_driver_conforms() {
    conforms(provider(Engine::Neo4j).await).await;
}

#[tokio::test]
#[ignore = "needs `make drivers-up`"]
async fn memgraph_driver_conforms() {
    conforms(provider(Engine::Memgraph).await).await;
}
