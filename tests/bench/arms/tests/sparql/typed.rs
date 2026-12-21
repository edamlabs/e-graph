//! The BFS over a typed, scoped ingest: the depths the scope's named graph gives. The ingest itself, read back and
//! retrieved from, is the driver's tests.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::path::{Path, PathBuf};

use arms::arm::UNREACHED;
use arms::graphalytics::Dataset;
use arms::model::Algorithm;
use arms::sparql::bfs;
use port::scope::Scope;
use sparql::bank::Engine;
use sparql::engine::open;
use sparql::ingest::rdf::ingest;
use sparql::mapping::Mapping;
use sparql::store::Triplestore;

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql-typed")
}

fn scoped(name: &str) -> Mapping {
    Mapping {
        scope: Some(name.parse::<Scope>().unwrap()),
        ..Mapping::default()
    }
}

fn bfs_on_typed(store: &mut dyn Triplestore) {
    let data = Dataset::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/resources/sparql/tiny")).unwrap();
    let map = scoped("alpha");
    ingest(store, &data.graph, &map).unwrap();
    let graph = map.graph().unwrap();
    let vertices: Vec<String> = data.graph.nodes.iter().map(|node| node.id.clone()).collect();
    let depth = bfs(
        store,
        graph.as_deref(),
        data.params(Algorithm::Bfs, 1).source.as_deref().unwrap(),
        data.directed,
        &vertices,
    )
    .unwrap();
    assert_eq!(depth["1"], 0);
    assert_eq!(depth["5"], 3);
    assert_eq!(depth["6"], UNREACHED);
}

#[test]
fn oxigraph_typed_bfs_agrees_with_the_dataset() {
    bfs_on_typed(open(Engine::Oxigraph, &work()).unwrap().as_mut());
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_typed_bfs() {
    bfs_on_typed(open(Engine::Fuseki, &work()).unwrap().as_mut());
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_typed_bfs() {
    bfs_on_typed(open(Engine::Qlever, &work()).unwrap().as_mut());
}
