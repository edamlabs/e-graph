//! The contract of `port::driver::Driver` as the SPARQL door meets it: one generic conformance over any driver, run on
//! each store. Oxigraph runs by default; `QLever` and Fuseki need Docker: `make sparql-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use kernel::model::graph::Graph;
use port::driver::Driver;
use port::retrieve::{Reference, Retrieve};
use port::scope::Scope;
use sparql::bank::{Engine, FUSEKI_PORT};
use sparql::engine::fuseki::FusekiStore;
use sparql::engine::remote::Remote;
use sparql::mapping::Mapping;
use sparql::provider::Provider;
use std::path::{Path, PathBuf};

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn mapping() -> Mapping {
    Mapping {
        scope: Some("driver".parse::<Scope>().unwrap()),
        ..Mapping::default()
    }
}

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql-driver")
}

fn provider(engine: Engine) -> Provider {
    Provider::open(engine, &work(), mapping()).unwrap()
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
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
async fn fuseki_driver_conforms() {
    conforms(provider(Engine::Fuseki)).await;
}

#[tokio::test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
async fn qlever_driver_conforms() {
    conforms(provider(Engine::Qlever)).await;
}

/// A user's own endpoint: a Fuseki this test starts stands for it, and the driver reaches it by URL alone.
#[tokio::test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
async fn remote_driver_conforms() {
    let _server = FusekiStore::open(&work().join("records")).unwrap();
    let base = format!("http://127.0.0.1:{FUSEKI_PORT}/ds");
    let remote = Remote {
        query: format!("{base}/sparql"),
        store: format!("{base}/data"),
        login: None,
    };
    conforms(Provider::remote(remote, mapping()).unwrap()).await;
}
