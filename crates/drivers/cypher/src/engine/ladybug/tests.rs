//! The engines against the fixture graph, flat as the bench loads it: Ladybug runs by default, the servers behind
//! `make drivers-test`. `typed.rs` holds the same engines loaded with real labels and types. What each engine computes
//! natively is measured in `tests/bench/arms`, never here.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use crate::ingest::flat;
use crate::mapping::Mapping;
use crate::model::{Dialect, Engine};
use crate::provider::Provider;
use kernel::model::graph::Graph;
use port::mode::Mode;
use std::path::{Path, PathBuf};

fn resources() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers")
}

fn fixture() -> Graph {
    serde_json::from_str(&std::fs::read_to_string(resources().join("flat.json")).unwrap()).unwrap()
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

#[tokio::test]
async fn ladybug_round_trip_reads_back_the_graph() {
    read_back_equals(Engine::Ladybug, Dialect::Cypher).await;
}
