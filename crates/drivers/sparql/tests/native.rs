//! The engines' own loaders: Oxigraph's bulk loader over a file (by default), Fuseki's `tdb.tdbloader` and `QLever`'s
//! index build (Docker: `make sparql-test`), and the counts that say what a load wrote.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_naming::Scope;
use egraph_sparql::bank::Engine;
use egraph_sparql::counts::Counts;
use egraph_sparql::dataset;
use egraph_sparql::engine::http::nquads;
use egraph_sparql::engine::memory::MemoryStore;
use egraph_sparql::error::Error;
use egraph_sparql::ingest::{Load, Race, Verified};
use egraph_sparql::mapping::Mapping;
use egraph_sparql::rdf::{decode, encode, held, triples};
use egraph_sparql::store::Triplestore;
use oxigraph::model::{GraphName, NamedNode};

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
fn dataset_reads_the_label_and_type_sidecars() {
    let data = dataset::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/resources/tiny-typed")).unwrap();
    let graph = data.graph();
    let nodes: Vec<_> = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.label.as_str(), node.name.as_str()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("1", "Person", "person:10"),
            ("2", "Person", "person:11"),
            ("3", "Tag", "tag:7"),
            ("4", "Post", "post:9"),
        ]
    );
    let edges: Vec<_> = graph.edges.iter().map(|edge| edge.label.as_str()).collect();
    assert_eq!(edges, ["knows", "knows", "hasInterest", "hasCreator"]);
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
fn oxigraph_reads_back_the_document_whichever_way_it_was_loaded() {
    let graph = typed();
    for load in [Load::Current, Load::Native, Load::Insert] {
        let dir = work(&format!("oxigraph-{load:?}"));
        let race = Race {
            graph: &graph,
            scope: scope("alpha"),
            work: &dir,
            full: true,
        };
        let measured = race.run(Engine::Oxigraph, load).unwrap();
        assert_eq!(measured.verified, Verified::Equal, "{load:?}");
    }
}

#[test]
fn oxigraph_file_load_replaces_its_graph_and_keeps_the_rest() {
    let dir = work("oxigraph-keeps");
    let mut store = MemoryStore::open().unwrap();
    let user = GraphName::NamedNode(NamedNode::new("http://example.org/user/graph").unwrap());
    let theirs = encode(&typed(), &Mapping::new(egraph_naming::Mode::Flat)).unwrap();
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
        egraph_sparql::engine::fuseki::load_offline(&dir.join("records"), &dir, &dir.join("none.nq")),
        Err(Error::Unsupported(_))
    ));
}

#[test]
#[ignore = "needs docker and the pinned Fuseki image; make sparql-test"]
fn fuseki_reads_back_the_document_whichever_way_it_was_loaded() {
    let graph = typed();
    for load in [Load::Current, Load::Native] {
        let dir = work(&format!("fuseki-{load:?}"));
        let race = Race {
            graph: &graph,
            scope: scope("alpha"),
            work: &dir,
            full: true,
        };
        assert_eq!(
            race.run(Engine::Fuseki, load).unwrap().verified,
            Verified::Equal,
            "{load:?}"
        );
    }
}

#[test]
#[ignore = "needs docker and the QLever image; make sparql-test"]
fn qlever_reads_back_the_document_its_index_was_built_from() {
    let dir = work("qlever");
    let race = Race {
        graph: &typed(),
        scope: scope("alpha"),
        work: &dir,
        full: true,
    };
    assert_eq!(
        race.run(Engine::Qlever, Load::Native).unwrap().verified,
        Verified::Equal
    );
}
