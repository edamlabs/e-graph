//! The RDF form is streamed, not built: the client's peak resident set while a graph is encoded and written stays
//! under a bound that does not depend on the graph, and what is written is what the serializer writes.
//!
//! The graph itself is the input and stays in memory; what is bounded is the encoding beside it. The measure is the
//! process's high-water mark above its level before the work.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::io::{Read, sink};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use egraph_core::model::graph::{Edge, Graph};
use egraph_naming::Mode;
use egraph_sparql::build;
use egraph_sparql::engine::http::{NTriples, nquads};
use egraph_sparql::engine::memory::MemoryStore;
use egraph_sparql::error::Error;
use egraph_sparql::mapping::Mapping;
use egraph_sparql::rdf::{encode, held, triples};
use egraph_sparql::resource::{peak_rss_kb, reset_peak, rss_kb};
use egraph_sparql::store::Triplestore;
use oxigraph::io::{RdfFormat, RdfSerializer};
use oxigraph::model::{GraphName, NamedNode};

/// Tests share one process, so one resident set: a test holds this from building its graph to its measure.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const NODES: usize = 20_000;
const EDGES: usize = 60_000;
/// A chunk and a resource with room: the bound the encoding is held to, independent of the graph.
const BOUND_KB: u64 = 16 << 10;

fn graph() -> Graph {
    let nodes = (0..NODES)
        .map(|i| {
            build::node(
                &format!("node-{i}"),
                ["Person", "Place", "Post"][i % 3],
                &format!("name {i}"),
                None,
            )
        })
        .collect();
    let edges = (0..EDGES)
        .map(|i| Edge {
            from: format!("node-{}", i % NODES),
            to: format!("node-{}", (i * 7 + 1) % NODES),
            label: ["KNOWS", "LIKES"][i % 2].to_owned(),
            weight: 1.0,
            props: None,
        })
        .collect();
    build::graph(None, None, nodes, edges)
}

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn name() -> GraphName {
    GraphName::NamedNode(NamedNode::new("http://example.org/graph/bench").unwrap())
}

/// How far the resident set of this process rose above its level before `work`, in kB.
fn peak_over(work: impl FnOnce()) -> u64 {
    reset_peak();
    let base = rss_kb();
    work();
    peak_rss_kb().saturating_sub(base)
}

#[test]
fn the_encoding_written_as_nquads_holds_a_batch_not_the_graph() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let graph = graph();
    let mapping = Mapping::new(Mode::Typed);
    let peak = peak_over(|| nquads(triples(&graph, &mapping).unwrap(), &name(), &mut sink()).unwrap());
    assert!(
        peak < BOUND_KB,
        "peak {} MiB over the graph, bound {} MiB",
        peak >> 10,
        BOUND_KB >> 10
    );
}

#[test]
fn the_request_body_holds_a_chunk_not_the_graph() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let graph = graph();
    let mapping = Mapping::new(Mode::Typed);
    let peak = peak_over(|| {
        std::io::copy(&mut NTriples::new(triples(&graph, &mapping).unwrap()), &mut sink()).unwrap();
    });
    assert!(
        peak < BOUND_KB,
        "peak {} MiB over the graph, bound {} MiB",
        peak >> 10,
        BOUND_KB >> 10
    );
}

#[test]
fn the_lines_written_are_the_serializers() {
    let graph = typed();
    let mapping = Mapping::new(Mode::Typed);
    let all = encode(&graph, &mapping).unwrap();
    let mut serializer = RdfSerializer::from_format(RdfFormat::NQuads).for_writer(Vec::new());
    for triple in &all {
        serializer
            .serialize_quad(triple.as_ref().in_graph(name().as_ref()))
            .unwrap();
    }
    let mut streamed = Vec::new();
    nquads(triples(&graph, &mapping).unwrap(), &name(), &mut streamed).unwrap();
    assert_eq!(streamed, serializer.finish().unwrap());

    let mut serializer = RdfSerializer::from_format(RdfFormat::NTriples).for_writer(Vec::new());
    for triple in &all {
        serializer.serialize_triple(triple).unwrap();
    }
    let mut body = Vec::new();
    NTriples::new(triples(&graph, &mapping).unwrap())
        .read_to_end(&mut body)
        .unwrap();
    assert_eq!(body, serializer.finish().unwrap());
}

#[test]
fn a_triple_that_cannot_be_made_ends_the_stream_with_its_error() {
    let graph = typed();
    let mapping = Mapping {
        base: "not an iri/".to_owned(),
        ..Mapping::new(Mode::Typed)
    };
    let mut store = MemoryStore::open().unwrap();
    let error = store.replace(name(), triples(&graph, &mapping).unwrap()).unwrap_err();
    assert!(matches!(error, Error::Rdf(_)), "{error}");

    let mut body = NTriples::new(triples(&graph, &mapping).unwrap());
    assert!(body.read_to_end(&mut Vec::new()).is_err());
    assert!(matches!(body.failure(), Some(Error::Rdf(_))));
}

#[test]
fn the_triples_held_are_the_triples_made() {
    let graph = typed();
    let mapping = Mapping::new(Mode::Typed);
    let all = encode(&graph, &mapping).unwrap();
    let made: Vec<_> = triples(&graph, &mapping).unwrap().map(Result::unwrap).collect();
    let kept: Vec<_> = held(all.clone()).map(Result::unwrap).collect();
    assert_eq!((made, kept), (all.clone(), all));
}
