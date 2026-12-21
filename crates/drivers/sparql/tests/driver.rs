//! The contract of `port::driver::Driver` as the SPARQL door meets it: one generic conformance over any driver, run on
//! each store. Oxigraph runs by default; `QLever` and Fuseki need Docker: `make sparql-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::path::{Path, PathBuf};

use kernel::model::graph::Graph;
use port::driver::Driver;
use port::retrieve::{Reference, Retrieve};
use port::scope::Scope;
use sparql::bank::Engine;
use sparql::mapping::Mapping;
use sparql::provider::Provider;

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn provider(engine: Engine) -> Provider {
    let mapping = Mapping {
        scope: Some("driver".parse::<Scope>().unwrap()),
        ..Mapping::default()
    };
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql-driver");
    Provider::open(engine, &work, mapping).unwrap()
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
async fn oxigraph_driver_conforms() {
    conforms(provider(Engine::Oxigraph)).await;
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
