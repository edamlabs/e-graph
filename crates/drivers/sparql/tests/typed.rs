//! The graph as RDF with real types: `rdf:type` from the node label, a predicate from the edge type, under an IRI base.
//! Oxigraph runs by default; `QLever` and Fuseki need Docker: `make sparql-test`.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_core::naming::{Kind, Mode, NamingError};
use egraph_sparql::algo::bfs;
use egraph_sparql::arm::open;
use egraph_sparql::bank::{Engine, TYPE_BASE, UNREACHED};
use egraph_sparql::dataset;
use egraph_sparql::error::Error;
use egraph_sparql::mapping::Mapping;
use egraph_sparql::rdf::{decode, encode, linked};
use egraph_sparql::store::Triplestore;
use oxigraph::model::NamedNode;
use oxigraph::model::vocab::rdf;
use serde_json::json;

const BASE: &str = "http://example.org/code/";

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn small() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            {"id": "a", "label": "Module", "name": "a"},
            {"id": "b", "label": "my-file", "name": "b", "parent": "a"}
        ],
        "edges": [{"from": "a", "to": "b", "label": "imports from", "weight": 1.5}]
    }))
    .unwrap()
}

fn mapping(mode: Mode, base: &str) -> Mapping {
    Mapping {
        mode,
        base: base.to_owned(),
    }
}

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql-typed")
}

fn pairs(pairs: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn round_trip(store: &mut dyn Triplestore, mode: Mode, graph: &Graph) {
    store.load(encode(graph, &mapping(mode, BASE)).unwrap()).unwrap();
    assert_eq!(&decode(store).unwrap(), graph);
}

fn holds_real_types(store: &mut dyn Triplestore, base: &str) {
    store
        .load(encode(&typed(), &mapping(Mode::Typed, base)).unwrap())
        .unwrap();
    let map = mapping(Mode::Typed, base);
    let cases = [
        (("Module", "imports", "Module"), pairs(&[("m1", "m2"), ("m2", "m1")])),
        (("File", "imports", "Module"), pairs(&[("a/ü.rs", "m2")])),
        (("Function", "calls", "Function"), pairs(&[("f1", "f2"), ("f2", "f1")])),
        (("data-class", "defined in", "File"), pairs(&[("d1", "b.rs")])),
        (("Function", "defined in", "data-class"), pairs(&[("f1", "d1")])),
    ];
    for ((from, kind, to), expected) in cases {
        assert_eq!(
            linked(store, &map, from, kind, to).unwrap(),
            expected,
            "{from} {kind} {to}"
        );
    }
}

fn bfs_on_typed(store: &mut dyn Triplestore) {
    let data = dataset::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/resources/tiny")).unwrap();
    store.load(encode(&data.graph(), &Mapping::default()).unwrap()).unwrap();
    let depth = bfs(store, data.source.as_deref().unwrap(), data.directed, &data.vertices).unwrap();
    assert_eq!(depth["1"], 0);
    assert_eq!(depth["5"], 3);
    assert_eq!(depth["6"], UNREACHED);
}

fn open_oxigraph() -> Box<dyn Triplestore> {
    open(Engine::Oxigraph, &work()).unwrap()
}

#[test]
fn typed_encoding_types_each_node_by_its_label_under_the_base() {
    let triples = encode(&small(), &mapping(Mode::Typed, BASE)).unwrap();
    let typed_as = |class: &str| {
        triples
            .iter()
            .any(|t| t.predicate == rdf::TYPE && t.object == NamedNode::new(format!("{BASE}{class}")).unwrap().into())
    };
    assert!(typed_as("Module"));
    assert!(typed_as("MyFile"));
}

#[test]
fn typed_encoding_links_nodes_by_a_predicate_of_the_edge_type() {
    let triples = encode(&small(), &mapping(Mode::Typed, BASE)).unwrap();
    let predicate = NamedNode::new(format!("{BASE}IMPORTS_FROM")).unwrap();
    assert_eq!(triples.iter().filter(|t| t.predicate == predicate).count(), 1);
}

#[test]
fn flat_encoding_writes_nothing_under_the_base() {
    let triples = encode(&small(), &mapping(Mode::Flat, BASE)).unwrap();
    assert!(triples.iter().all(|t| !t.predicate.as_str().starts_with(BASE)));
    assert!(triples.iter().all(|t| !t.object.to_string().contains(BASE)));
}

#[test]
fn the_default_mapping_is_typed_under_the_driver_base() {
    let mapping = Mapping::default();
    assert_eq!((mapping.mode, mapping.base.as_str()), (Mode::Typed, TYPE_BASE));
}

#[test]
fn two_labels_with_one_name_are_refused() {
    let mut graph = small();
    graph.nodes[1].label = "module".to_owned();
    let error = encode(&graph, &Mapping::default()).unwrap_err();
    assert!(
        matches!(error, Error::Naming(NamingError::Collision { kind: Kind::Node, .. })),
        "{error}"
    );
}

#[test]
fn a_node_and_an_edge_with_one_name_are_refused_under_one_base() {
    let mut graph = small();
    graph.nodes[0].label = "IMPORTS".to_owned();
    graph.edges[0].label = "imports".to_owned();
    let error = encode(&graph, &Mapping::default()).unwrap_err();
    assert!(matches!(error, Error::Naming(NamingError::Overlap { .. })), "{error}");
}

#[test]
fn an_iri_base_that_is_not_one_is_refused() {
    let error = encode(&small(), &mapping(Mode::Typed, "not an iri/")).unwrap_err();
    assert!(matches!(error, Error::Rdf(_)), "{error}");
}

#[test]
fn oxigraph_typed_round_trip_reads_back_the_graph() {
    round_trip(open_oxigraph().as_mut(), Mode::Typed, &typed());
}

#[test]
fn oxigraph_flat_round_trip_reads_back_the_graph() {
    round_trip(open_oxigraph().as_mut(), Mode::Flat, &typed());
}

#[test]
fn oxigraph_typed_holds_real_types() {
    holds_real_types(open_oxigraph().as_mut(), BASE);
    holds_real_types(open_oxigraph().as_mut(), TYPE_BASE);
}

#[test]
fn oxigraph_typed_bfs_agrees_with_the_dataset() {
    bfs_on_typed(open_oxigraph().as_mut());
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_typed_round_trip_types_and_bfs() {
    let mut store = open(Engine::Fuseki, &work()).unwrap();
    round_trip(store.as_mut(), Mode::Typed, &typed());
    holds_real_types(store.as_mut(), BASE);
    bfs_on_typed(store.as_mut());
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_typed_round_trip_types_and_bfs() {
    let mut store = open(Engine::Qlever, &work()).unwrap();
    round_trip(store.as_mut(), Mode::Typed, &typed());
    holds_real_types(store.as_mut(), BASE);
    bfs_on_typed(store.as_mut());
}
