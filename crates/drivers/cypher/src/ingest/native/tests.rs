//! The engines' own importers: the files a driver stages for them and the counts that say what an import wrote.
//! Ladybug's `COPY` is its native path and runs by default; the servers' importers are the ignored tests of
//! `tests/integration/tests/drivers/cypher/typed.rs`' kind, behind `make drivers-test`. The race that times them is `tests/bench/arms`'.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use crate::ingest::counts::Counts;
use crate::mapping::Mapping;
use crate::model::{Dialect, Engine};
use crate::provider::Provider;
use kernel::model::graph::Graph;
use port::scope::Scope;
use std::fs;
use std::path::{Path, PathBuf};

fn resource(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn typed() -> Graph {
    serde_json::from_str(&fs::read_to_string(resource("../../../tests/resources/drivers/typed.json")).unwrap()).unwrap()
}

fn alpha() -> Mapping {
    Mapping {
        scope: Some("alpha".parse::<Scope>().unwrap()),
        ..Mapping::default()
    }
}

#[test]
fn counts_say_how_many_of_each_label_and_type() {
    let counts = Counts::of(&alpha(), &typed()).unwrap();
    assert_eq!(
        counts.nodes.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        [("DataClass", 1), ("File", 2), ("Function", 2), ("Module", 2)]
    );
    assert_eq!(
        counts.edges.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        [("CALLS", 3), ("DEFINED_IN", 2), ("IMPORTS", 3)]
    );
}

#[tokio::test]
async fn ladybug_copy_is_the_native_path_and_its_counts_are_the_documents() {
    let graph = typed();
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 2, alpha())
        .await
        .unwrap();
    provider.load(&graph).await.unwrap();
    let expected = Counts::of(&alpha(), &graph).unwrap();
    assert_eq!(provider.counts(&expected).await.unwrap(), expected);
    assert_eq!(
        provider.read().await.unwrap(),
        crate::ingest::flat::canon(&graph).unwrap()
    );
}

#[tokio::test]
async fn a_scope_that_holds_less_counts_less() {
    let graph = typed();
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 2, alpha())
        .await
        .unwrap();
    provider.load(&graph).await.unwrap();
    let expected = Counts::of(&alpha(), &graph).unwrap();
    let other = provider.scoped("beta".parse().unwrap());
    let seen = other.counts(&expected).await.unwrap();
    assert!(seen.nodes.values().chain(seen.edges.values()).all(|count| *count == 0));
}
