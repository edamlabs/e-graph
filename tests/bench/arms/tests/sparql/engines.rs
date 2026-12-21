//! BFS depths exact against each engine, property paths agreeing with BFS.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use arms::arm::UNREACHED;
use arms::graphalytics::Dataset;
use arms::model::Algorithm;
use arms::sparql::{bfs, reach};
use port::mode::Mode;
use sparql::bank::Engine;
use sparql::engine::open;
use sparql::ingest::rdf::triples;
use sparql::mapping::Mapping;
use sparql::store::Triplestore;

fn resources(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/resources/sparql")
        .join(name)
}

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql")
}

fn depths(store: &mut dyn Triplestore, name: &str) -> HashMap<String, i64> {
    let data = Dataset::read(&resources(name)).unwrap();
    store
        .load(triples(&data.graph, &Mapping::new(Mode::Flat)).unwrap())
        .unwrap();
    let vertices: Vec<String> = data.graph.nodes.iter().map(|node| node.id.clone()).collect();
    bfs(
        store,
        None,
        data.params(Algorithm::Bfs, 1).source.as_deref().unwrap(),
        data.directed,
        &vertices,
    )
    .unwrap()
}

fn expect(pairs: &[(&str, i64)]) -> HashMap<String, i64> {
    pairs.iter().map(|(v, d)| ((*v).to_owned(), *d)).collect()
}

fn directed_bfs(store: &mut dyn Triplestore) {
    let unreached = UNREACHED;
    assert_eq!(
        depths(store, "tiny"),
        expect(&[
            ("1", 0),
            ("2", 1),
            ("3", 1),
            ("4", 2),
            ("5", 3),
            ("6", unreached),
            ("7", unreached)
        ])
    );
}

fn undirected_bfs(store: &mut dyn Triplestore) {
    let unreached = UNREACHED;
    assert_eq!(
        depths(store, "tiny-undirected"),
        expect(&[
            ("1", 0),
            ("2", 1),
            ("3", 1),
            ("4", 2),
            ("5", 2),
            ("6", 1),
            ("7", unreached)
        ])
    );
}

/// The property path names the same vertices BFS reaches: reachability is the one thing both can say.
fn path_matches_bfs(store: &mut dyn Triplestore) {
    let found = depths(store, "tiny");
    let mut by_bfs: Vec<String> = found
        .into_iter()
        .filter(|(_, d)| *d != UNREACHED)
        .map(|(v, _)| v)
        .collect();
    by_bfs.sort();
    assert_eq!(reach(store, None, "1").unwrap(), by_bfs);
}

fn open_engine(kind: Engine) -> Box<dyn Triplestore> {
    open(kind, &work()).unwrap()
}

#[test]
fn oxigraph_bfs_directed() {
    directed_bfs(open_engine(Engine::Oxigraph).as_mut());
}

#[test]
fn oxigraph_bfs_undirected() {
    undirected_bfs(open_engine(Engine::Oxigraph).as_mut());
}

#[test]
fn oxigraph_path_matches_bfs() {
    path_matches_bfs(open_engine(Engine::Oxigraph).as_mut());
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_bfs() {
    let mut store = open_engine(Engine::Fuseki);
    directed_bfs(store.as_mut());
    undirected_bfs(store.as_mut());
    path_matches_bfs(store.as_mut());
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_bfs() {
    let mut store = open_engine(Engine::Qlever);
    directed_bfs(store.as_mut());
    undirected_bfs(store.as_mut());
    path_matches_bfs(store.as_mut());
}
