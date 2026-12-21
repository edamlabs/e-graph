//! The graph as RDF with real types: `rdf:type` from the node label, a predicate from the edge type, under an IRI base.
//! Oxigraph runs by default; `QLever` and Fuseki need Docker: `make sparql-test`. The BFS over a scoped ingest is `tests/bench/arms`'.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kernel::model::graph::Graph;
use oxigraph::model::vocab::rdf;
use oxigraph::model::{GraphName, Literal, NamedNode, Triple};
use port::mode::Mode;
use port::names::{Kind, NamingError};
use port::retrieve::{Answer, Direction, Reference, Retrieve};
use port::scope::Scope;
use serde_json::json;
use sparql::bank::{Engine, TYPE_BASE};
use sparql::engine::open;
use sparql::error::Error;
use sparql::ingest::rdf::{encode, held, ingest};
use sparql::mapping::Mapping;
use sparql::retrieve::decode::{decode, linked};
use sparql::retrieve::retrieve;
use sparql::store::{Triples, Triplestore};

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

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

fn scoped(name: &str) -> Mapping {
    Mapping {
        scope: Some(scope(name)),
        ..Mapping::default()
    }
}

fn mapping(mode: Mode, base: &str) -> Mapping {
    Mapping {
        mode,
        base: base.to_owned(),
        scope: Some(scope("alpha")),
    }
}

fn work() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sparql-typed")
}

fn pairs(pairs: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn round_trip(store: &mut dyn Triplestore, mode: Mode, graph: &Graph) {
    let map = mapping(mode, BASE);
    ingest(store, graph, &map).unwrap();
    assert_eq!(&decode(store, map.graph().unwrap().as_deref()).unwrap(), graph);
}

fn holds_real_types(store: &mut dyn Triplestore, base: &str) {
    let map = mapping(Mode::Typed, base);
    ingest(store, &typed(), &map).unwrap();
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

/// What the fixture's ingest holds, asked as retrieval where it was once asked as a traversal: the shortest path by
/// hops from `f1` to each node, and what one edge out of `f1` reaches, each equal to the oracle's.
fn paths_agree(store: &mut dyn Triplestore) {
    let graph = typed();
    let map = scoped("alpha");
    ingest(store, &graph, &map).unwrap();
    let oracle = Reference::of(&graph);
    let mut hops = Vec::new();
    for to in ["f1", "f2", "d1", "b.rs", "m1", "m2", "a/ü.rs"] {
        let request = Retrieve::Path {
            from: "f1".to_owned(),
            to: to.to_owned(),
        };
        let answer = retrieve(store, &map, &request).unwrap();
        assert!(oracle.agrees(&request, &answer), "{request:?}\n  store: {answer:?}");
        // ### The oracle agreed above, so a path answer is the only variant left.
        hops.push(match answer {
            Answer::Path(path) => path.map(|path| path.length()),
            _ => None,
        });
    }
    assert_eq!(hops, [Some(0), Some(1), Some(1), Some(2), None, None, None]);
    let out = Retrieve::Neighbours {
        id: "f1".to_owned(),
        direction: Direction::Out,
        kind: None,
    };
    let answer = retrieve(store, &map, &out).unwrap();
    assert!(oracle.agrees(&out, &answer), "{out:?}\n  store: {answer:?}");
    assert_eq!(answer, Answer::Ids(["d1".to_owned(), "f2".to_owned()].into()));
}

const FOREIGN_SUBJECT: &str = "http://example.org/user/s";
const FOREIGN_PREDICATE: &str = "http://example.org/user/p";
const FOREIGN_GRAPH: &str = "http://example.org/user/graph";

fn foreign(value: &str) -> Triples<'static> {
    held(vec![Triple::new(
        NamedNode::new(FOREIGN_SUBJECT).unwrap(),
        NamedNode::new(FOREIGN_PREDICATE).unwrap(),
        Literal::from(value),
    )])
}

fn values(store: &dyn Triplestore, pattern: &str) -> BTreeSet<String> {
    store
        .select(&format!("SELECT ?o WHERE {{ {pattern} }}"))
        .unwrap()
        .into_iter()
        .filter_map(|mut row| row.remove("o"))
        .collect()
}

fn texts(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Where an engine puts the user's default-graph triple when asked without a dataset: Oxigraph and the real default
/// graph answer it alone; Fuseki's unqualified default is the union of the named graphs (the real one is
/// `urn:x-arq:DefaultGraph`); `QLever`'s is the union of every graph.
struct Default {
    pattern: &'static str,
    expected: &'static [&'static str],
}

const OXIGRAPH_DEFAULT: Default = Default {
    pattern: "{triple}",
    expected: &["default"],
};
const FUSEKI_DEFAULT: Default = Default {
    pattern: "GRAPH <urn:x-arq:DefaultGraph> { {triple} }",
    expected: &["default"],
};
const QLEVER_DEFAULT: Default = Default {
    pattern: "{triple}",
    expected: &["default", "named"],
};

/// The user's triples, one in the default graph and one in a named graph of theirs, still there and still alone.
fn foreign_intact(store: &dyn Triplestore, default: &Default, when: &str) {
    let triple = format!("<{FOREIGN_SUBJECT}> <{FOREIGN_PREDICATE}> ?o");
    assert_eq!(
        values(store, &format!("GRAPH <{FOREIGN_GRAPH}> {{ {triple} }}")),
        texts(&["named"]),
        "{when}"
    );
    assert_eq!(
        values(store, &default.pattern.replace("{triple}", &triple)),
        texts(default.expected),
        "{when}"
    );
}

/// One edge fewer than the typed fixture, ids shared with it on purpose.
fn beta() -> Graph {
    let mut graph = typed();
    graph.edges.truncate(1);
    graph
}

fn scopes_replace_only_their_own(store: &mut dyn Triplestore, default: &Default) {
    store.replace(GraphName::DefaultGraph, foreign("default")).unwrap();
    store
        .replace(
            GraphName::NamedNode(NamedNode::new(FOREIGN_GRAPH).unwrap()),
            foreign("named"),
        )
        .unwrap();
    let (alpha, beta_map) = (scoped("alpha"), scoped("beta"));
    let (alpha_graph, beta_graph) = (alpha.graph().unwrap(), beta_map.graph().unwrap());
    ingest(store, &typed(), &alpha).unwrap();
    ingest(store, &beta(), &beta_map).unwrap();
    foreign_intact(store, default, "after both ingests");
    assert_eq!(decode(store, alpha_graph.as_deref()).unwrap(), typed());
    assert_eq!(decode(store, beta_graph.as_deref()).unwrap(), beta());

    ingest(store, &small(), &alpha).unwrap();
    foreign_intact(store, default, "after A is ingested again");
    assert_eq!(decode(store, alpha_graph.as_deref()).unwrap(), small());
    assert_eq!(decode(store, beta_graph.as_deref()).unwrap(), beta());
    assert_eq!(
        linked(store, &alpha, "Module", "imports from", "my-file").unwrap(),
        pairs(&[("a", "b")])
    );
    assert_eq!(
        linked(store, &beta_map, "Module", "imports from", "my-file").unwrap(),
        pairs(&[])
    );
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
fn a_typed_ingest_without_a_scope_is_refused() {
    let mut store = open_oxigraph();
    let error = ingest(store.as_mut(), &small(), &Mapping::default()).unwrap_err();
    assert!(matches!(error, Error::NoScope), "{error}");
}

#[test]
fn a_scope_writes_into_the_named_graph_under_the_base() {
    let map = scoped("alpha");
    assert_eq!(
        map.graph().unwrap().as_deref(),
        Some(format!("{TYPE_BASE}graph/alpha").as_str())
    );
    assert_eq!(Mapping::new(Mode::Flat).graph().unwrap(), None);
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
fn oxigraph_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(open_oxigraph().as_mut(), &OXIGRAPH_DEFAULT);
}

#[test]
fn oxigraph_typed_paths_agree_with_the_fixture() {
    paths_agree(open_oxigraph().as_mut());
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(open(Engine::Fuseki, &work()).unwrap().as_mut(), &FUSEKI_DEFAULT);
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_scopes_replace_only_their_own() {
    scopes_replace_only_their_own(open(Engine::Qlever, &work()).unwrap().as_mut(), &QLEVER_DEFAULT);
}

#[test]
#[ignore = "needs Docker and the secoresearch/fuseki image: make sparql-test"]
fn fuseki_typed_round_trip_types_and_paths() {
    let mut store = open(Engine::Fuseki, &work()).unwrap();
    round_trip(store.as_mut(), Mode::Typed, &typed());
    holds_real_types(store.as_mut(), BASE);
    paths_agree(store.as_mut());
}

#[test]
#[ignore = "needs Docker and the adfreiburg/qlever image: make sparql-test"]
fn qlever_typed_round_trip_types_and_paths() {
    let mut store = open(Engine::Qlever, &work()).unwrap();
    round_trip(store.as_mut(), Mode::Typed, &typed());
    holds_real_types(store.as_mut(), BASE);
    paths_agree(store.as_mut());
}
