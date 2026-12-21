//! The engines' own loaders: Oxigraph's bulk loader over a file (by default), Fuseki's `tdb.tdbloader` and `QLever`'s
//! index build (Docker: `make sparql-test`), and the counts that say what a load wrote. The race that times them is
//! `tests/bench/arms`'.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use kernel::model::graph::Graph;
use oxigraph::model::{GraphName, NamedNode};
use port::scope::Scope;
use sparql::engine::http::nquads;
use sparql::engine::memory::MemoryStore;
use sparql::error::Error;
use sparql::ingest::counts::Counts;
use sparql::ingest::rdf::{encode, held, triples};
use sparql::mapping::Mapping;
use sparql::retrieve::decode::decode;
use sparql::store::Triplestore;

fn typed() -> Graph {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

fn alpha() -> Mapping {
    Mapping {
        scope: Some(scope("alpha")),
        ..Mapping::default()
    }
}

fn work(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sparql-native-{name}"));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn counts_say_how_many_of_each_class_and_how_many_pairs_of_each_predicate() {
    let mut graph = typed();
    let again = graph.edges[3].clone();
    graph.edges.push(again);
    let counts = Counts::of(&graph).unwrap();
    assert_eq!(
        counts.nodes.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        [("DataClass", 1), ("File", 2), ("Function", 2), ("Module", 2)]
    );
    // ### A parallel edge is one typed triple: the predicate counts pairs, the edge resources count edges.
    assert_eq!(
        counts.edges.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        [("CALLS", 2), ("DEFINED_IN", 2), ("IMPORTS", 3)]
    );
    assert_eq!((counts.total_nodes, counts.total_edges), (7, 9));
}

#[test]
fn oxigraph_file_load_replaces_its_graph_and_keeps_the_rest() {
    let dir = work("oxigraph-keeps");
    let mut store = MemoryStore::open().unwrap();
    let user = GraphName::NamedNode(NamedNode::new("http://example.org/user/graph").unwrap());
    let theirs = encode(&typed(), &Mapping::new(port::mode::Mode::Flat)).unwrap();
    store.replace(user.clone(), held(theirs.clone())).unwrap();
    let map = alpha();
    let name = GraphName::NamedNode(NamedNode::new(map.graph().unwrap().unwrap()).unwrap());
    let file = dir.join("alpha.nq");
    for _ in 0..2 {
        nquads(
            triples(&typed(), &map).unwrap(),
            &name,
            &mut File::create(&file).unwrap(),
        )
        .unwrap();
        store.load_file(&name, &file).unwrap();
        assert_eq!(decode(&store, map.graph().unwrap().as_deref()).unwrap(), typed());
    }
    let counted = store
        .select("SELECT (COUNT(*) AS ?count) FROM <http://example.org/user/graph> WHERE { ?s ?p ?o }")
        .unwrap();
    // ### A graph is a set: the parallel edge's repeated `eg:link` triple is one.
    assert_eq!(
        counted[0]["count"],
        theirs.iter().collect::<HashSet<_>>().len().to_string()
    );
}

#[test]
fn a_load_into_a_store_that_has_data_is_refused_where_the_loader_builds_a_database() {
    let dir = work("fuseki-refuses");
    fs::write(dir.join("stale"), "x").unwrap();
    assert!(matches!(
        sparql::engine::fuseki::load_offline(&dir.join("records"), &dir, &dir.join("none.nq")),
        Err(Error::Unsupported(_))
    ));
}
