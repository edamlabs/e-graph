//! The driver against each engine: a graph out and back equal, BFS depths exact, property paths agreeing with BFS.
//!
//! Oxigraph runs by default. `QLever` and Fuseki need Docker and their images: `make sparql-test` runs them.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_naming::Mode;
use egraph_sparql::algo::{bfs, reach};
use egraph_sparql::arm::open;
use egraph_sparql::bank::{Engine, UNREACHED};
use egraph_sparql::dataset;
use egraph_sparql::error::Error;
use egraph_sparql::mapping::Mapping;
use egraph_sparql::rdf::{decode, encode, triples};
use egraph_sparql::store::Triplestore;
use serde_json::json;

fn resources(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/resources").join(name)
}

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql")
}

/// Ids with spaces, a slash and a non-ASCII letter; a parent chain, every optional field, a multi-edge, odd weights.
fn fixture() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "domain": "test",
        "title": "round \"trip\"",
        "nodes": [
            { "id": "root dir", "label": "Module", "name": "root", "parent": null },
            { "id": "a/ü.rs", "label": "File", "name": "ü.rs", "parent": "root dir",
              "metrics": { "loc": 200.0, "ratio": 0.25 }, "props": { "tags": ["x", "y"], "n": 1 },
              "source": { "uri": "a/ü.rs", "range": [1, 9] } },
            { "id": "z", "label": "File", "name": "line\nbreak", "parent": "root dir" }
        ],
        "edges": [
            { "from": "a/ü.rs", "to": "z", "label": "imports", "weight": 1.0 },
            { "from": "a/ü.rs", "to": "z", "label": "imports", "weight": 2.5, "props": { "line": 3 } },
            { "from": "z", "to": "a/ü.rs", "label": "calls", "weight": 0.5 }
        ]
    }))
    .unwrap()
}

fn roundtrip(store: &mut dyn Triplestore) {
    let graph = fixture();
    store.load(triples(&graph, &Mapping::new(Mode::Flat)).unwrap()).unwrap();
    assert_eq!(decode(store, None).unwrap(), graph);
}

fn depths(store: &mut dyn Triplestore, name: &str) -> HashMap<String, i64> {
    let data = dataset::read(&resources(name)).unwrap();
    store
        .load(triples(&data.graph(), &Mapping::new(Mode::Flat)).unwrap())
        .unwrap();
    bfs(
        store,
        None,
        data.source.as_deref().unwrap(),
        data.directed,
        &data.vertices,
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
fn oxigraph_roundtrip() {
    roundtrip(open_engine(Engine::Oxigraph).as_mut());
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
fn encode_refuses_what_the_vocabulary_cannot_carry() {
    let mut graph = fixture();
    graph
        .signals
        .push(serde_json::from_value(json!({ "id": "s", "kind": "k", "severity": "info", "nodes": ["z"] })).unwrap());
    assert!(matches!(
        encode(&graph, &Mapping::default()),
        Err(Error::Unsupported(_))
    ));
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_roundtrip_and_bfs() {
    let mut store = open_engine(Engine::Fuseki);
    roundtrip(store.as_mut());
    directed_bfs(store.as_mut());
    undirected_bfs(store.as_mut());
    path_matches_bfs(store.as_mut());
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_roundtrip_and_bfs() {
    let mut store = open_engine(Engine::Qlever);
    roundtrip(store.as_mut());
    directed_bfs(store.as_mut());
    undirected_bfs(store.as_mut());
    path_matches_bfs(store.as_mut());
}
