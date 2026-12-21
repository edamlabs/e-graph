//! The engines' own loaders: Oxigraph's bulk loader over a file (by default), Fuseki's `tdb.tdbloader` and `QLever`'s
//! index build (Docker: `make sparql-test`), and the counts that say what a load wrote. The race that times them is
//! `tests/bench/arms`'.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use crate::ingest::counts::Counts;
use kernel::model::graph::Graph;
use std::fs;
use std::path::Path;

fn typed() -> Graph {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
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
