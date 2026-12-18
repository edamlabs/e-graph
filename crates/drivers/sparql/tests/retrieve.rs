//! The five retrieval questions over a typed, scoped ingest, each answered by the store and checked against the graph in
//! process. Oxigraph runs by default; `QLever` and Fuseki need Docker: `make sparql-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_naming::Scope;
use egraph_naming::retrieve::{Direction, Hops, Reference, Retrieve, Shape};
use egraph_sparql::arm::open;
use egraph_sparql::bank::Engine;
use egraph_sparql::error::Error;
use egraph_sparql::mapping::Mapping;
use egraph_sparql::rdf::ingest;
use egraph_sparql::retrieve::retrieve;
use egraph_sparql::store::Triplestore;
use serde_json::json;

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A second scope's graph: shares ids and labels with the first, answers differently.
fn other() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            {"id": "m1", "label": "Module", "name": "other"},
            {"id": "z", "label": "Module", "name": "z"},
            {"id": "f1", "label": "Function", "name": "elsewhere"},
            {"id": "w", "label": "Widget", "name": "tab\there \"q\" \\ back\r\nline"}
        ],
        "edges": [
            {"from": "m1", "to": "z", "label": "imports", "weight": 1.0},
            {"from": "z", "to": "f1", "label": "calls", "weight": 1.0},
            {"from": "z", "to": "w", "label": "contains", "weight": 1.0}
        ]
    }))
    .unwrap()
}

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql-retrieve")
}

fn scoped(name: &str) -> Mapping {
    Mapping {
        scope: Some(name.parse::<Scope>().unwrap()),
        ..Mapping::default()
    }
}

fn lookup(id: &str) -> Retrieve {
    Retrieve::Lookup { id: id.to_owned() }
}

fn neighbours(id: &str, direction: Direction, kind: Option<&str>) -> Retrieve {
    Retrieve::Neighbours {
        id: id.to_owned(),
        direction,
        kind: kind.map(str::to_owned),
    }
}

fn pattern(from: &str, kind: &str, to: &str, name: Option<&str>) -> Retrieve {
    Retrieve::Pattern {
        from: from.to_owned(),
        kind: kind.to_owned(),
        to: to.to_owned(),
        name: name.map(str::to_owned),
    }
}

fn path(from: &str, to: &str) -> Retrieve {
    Retrieve::Path {
        from: from.to_owned(),
        to: to.to_owned(),
    }
}

fn subgraph(id: &str, hops: u8, direction: Direction) -> Retrieve {
    Retrieve::Subgraph {
        id: id.to_owned(),
        hops: Hops::new(hops).unwrap(),
        direction,
    }
}

/// What the fixtures' quirks ask for: a quote, a backslash and a line break in a name, an empty name, a slash and an umlaut in an id,
/// a label that is not an identifier, a type with two edges between the same ends, a label and an id the store lacks.
fn cases() -> Vec<Retrieve> {
    vec![
        lookup("m1"),
        lookup("a/ü.rs"),
        lookup("f2"),
        lookup("nope"),
        neighbours("m2", Direction::Out, None),
        neighbours("m2", Direction::In, None),
        neighbours("m2", Direction::Both, Some("imports")),
        neighbours("f1", Direction::Out, Some("calls")),
        neighbours("f1", Direction::Both, None),
        neighbours("f1", Direction::Out, Some("no such type")),
        neighbours("nope", Direction::Both, None),
        pattern("Module", "imports", "Module", Some("core \"quoted\"")),
        pattern("Module", "imports", "Module", Some("util")),
        pattern("File", "imports", "Module", None),
        pattern("Function", "calls", "Function", Some("")),
        pattern("data-class", "defined in", "File", Some("b.rs")),
        pattern("Function", "defined in", "data-class", None),
        pattern("Module", "imports", "Module", Some("absent")),
        pattern("Module", "contains", "Widget", Some("tab\there \"q\" \\ back\r\nline")),
        pattern("No Such Label", "imports", "Module", None),
        pattern("Module", "no such type", "Module", None),
        path("f1", "b.rs"),
        path("f2", "b.rs"),
        path("m1", "m1"),
        path("a/ü.rs", "m1"),
        path("b.rs", "f1"),
        path("f1", "nope"),
        path("nope", "f1"),
        subgraph("f1", 1, Direction::Both),
        subgraph("f1", 2, Direction::Out),
        subgraph("m2", 3, Direction::In),
        subgraph("b.rs", 3, Direction::Both),
        subgraph("a/ü.rs", 1, Direction::Out),
        subgraph("nope", 2, Direction::Both),
    ]
}

fn answers_equal_the_oracle(store: &dyn Triplestore, mapping: &Mapping, graph: &Graph) {
    let oracle = Reference::of(graph);
    let sampled = Shape::ALL.into_iter().flat_map(|shape| oracle.sample(11, shape, 25));
    for request in cases().into_iter().chain(sampled) {
        let answer = retrieve(store, mapping, &request).unwrap();
        assert!(
            oracle.agrees(&request, &answer),
            "{request:?}\n  store:  {answer:?}\n  oracle: {:?}",
            oracle.answer(&request)
        );
    }
}

fn retrieval_matches_the_oracle(engine: Engine) {
    let mut store = open(engine, &work()).unwrap();
    let mapping = scoped("retrieve");
    ingest(store.as_mut(), &typed(), &mapping).unwrap();
    answers_equal_the_oracle(store.as_ref(), &mapping, &typed());
}

/// Two scopes in one store, ids and labels shared: each answers from its own named graph and never the other's.
fn retrieval_stays_in_its_scope(engine: Engine) {
    let mut store = open(engine, &work()).unwrap();
    let (alpha, beta) = (scoped("retrieve"), scoped("retrieve-other"));
    ingest(store.as_mut(), &typed(), &alpha).unwrap();
    ingest(store.as_mut(), &other(), &beta).unwrap();
    answers_equal_the_oracle(store.as_ref(), &alpha, &typed());
    answers_equal_the_oracle(store.as_ref(), &beta, &other());
}

fn retrieval_needs_a_scope_and_a_typed_mapping(engine: Engine) {
    let store = open(engine, &work()).unwrap();
    let flat = Mapping::new(egraph_naming::Mode::Flat);
    assert!(matches!(
        retrieve(store.as_ref(), &flat, &lookup("m1")),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(
        retrieve(store.as_ref(), &Mapping::default(), &lookup("m1")),
        Err(Error::NoScope)
    ));
}

fn retrieval_refuses_a_label_with_no_name(engine: Engine) {
    let mut store = open(engine, &work()).unwrap();
    let mapping = scoped("retrieve");
    ingest(store.as_mut(), &typed(), &mapping).unwrap();
    let unnameable = pattern("ü", "imports", "Module", None);
    assert!(matches!(
        retrieve(store.as_ref(), &mapping, &unnameable),
        Err(Error::Naming(_))
    ));
}

#[test]
fn oxigraph_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Oxigraph);
}

#[test]
fn oxigraph_retrieval_stays_in_its_scope() {
    retrieval_stays_in_its_scope(Engine::Oxigraph);
}

#[test]
fn oxigraph_retrieval_needs_a_scope_and_a_typed_mapping() {
    retrieval_needs_a_scope_and_a_typed_mapping(Engine::Oxigraph);
}

#[test]
fn oxigraph_retrieval_refuses_a_label_with_no_name() {
    retrieval_refuses_a_label_with_no_name(Engine::Oxigraph);
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Fuseki);
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_retrieval_stays_in_its_scope() {
    retrieval_stays_in_its_scope(Engine::Fuseki);
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_retrieval_matches_the_oracle() {
    retrieval_matches_the_oracle(Engine::Qlever);
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_retrieval_stays_in_its_scope() {
    retrieval_stays_in_its_scope(Engine::Qlever);
}
