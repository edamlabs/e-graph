//! The driver against each engine: a graph out and back equal. The BFS over the same stores is `tests/bench/arms`'.
//!
//! Oxigraph runs by default. `QLever` and Fuseki need Docker and their images: `make sparql-test` runs them.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a failed lookup is the test failing")]

use std::path::{Path, PathBuf};

use kernel::model::graph::Graph;
use port::mode::Mode;
use serde_json::json;
use sparql::bank::Engine;
use sparql::engine::open;
use sparql::error::Error;
use sparql::ingest::rdf::{encode, triples};
use sparql::mapping::Mapping;
use sparql::retrieve::decode::decode;
use sparql::store::Triplestore;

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

fn open_engine(kind: Engine) -> Box<dyn Triplestore> {
    open(kind, &work()).unwrap()
}

#[test]
fn oxigraph_roundtrip() {
    roundtrip(open_engine(Engine::Oxigraph).as_mut());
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
fn fuseki_roundtrip() {
    roundtrip(open_engine(Engine::Fuseki).as_mut());
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_roundtrip() {
    roundtrip(open_engine(Engine::Qlever).as_mut());
}
