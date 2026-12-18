//! The mechanism end to end over a toy domain: annotators exist here only as probes, never in the engine.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss,
    reason = "a failed write or lookup is the test failing; a toy line count fits a float"
)]

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::time::Duration;

use egraph_core::model::annotation::{Aggregation, ErrorKind, Namespace};
use egraph_core::model::graph::Graph;
use egraph_engine::annotator::{
    API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Put, Refusal, Registry, Scope,
};
use serde_json::{Value, json};
use toy::{Toy, scan, tree};

#[path = "support/toy.rs"]
mod toy;

type Body = dyn Fn(&Input<'_>) -> Result<Patch, Failure> + Send + Sync;

struct Probe {
    manifest: Manifest,
    body: Box<Body>,
}

impl Annotator for Probe {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        (self.body)(input)
    }
}

fn manifest(name: &str, scope: Scope, stage: u32, reads: &[&str]) -> Manifest {
    Manifest {
        namespace: Namespace {
            name: name.into(),
            version: "1".into(),
            provenance: format!("probe:{name}@1"),
            rollup: BTreeMap::from([("n".into(), Aggregation::Sum)]),
            schema: None,
        },
        scope,
        mode: Mode::Direct,
        stage,
        reads: reads.iter().map(|r| (*r).into()).collect(),
        languages: vec![],
        content: Content::None,
        cascade: Cascade::None,
        api_version: API_VERSION,
    }
}

fn probe(
    manifest: Manifest,
    body: impl Fn(&Input<'_>) -> Result<Patch, Failure> + Send + Sync + 'static,
) -> Arc<dyn Annotator> {
    Arc::new(Probe {
        manifest,
        body: Box::new(body),
    })
}

fn put(target: &str, key: &str, value: Value) -> Put {
    Put {
        target: target.into(),
        key: key.into(),
        value,
    }
}

fn registry(annotators: Vec<Arc<dyn Annotator>>) -> Registry {
    let mut registry = Registry::new();
    for a in annotators {
        registry.add(a).unwrap();
    }
    registry
}

fn node_len() -> Arc<dyn Annotator> {
    probe(manifest("len", Scope::Node, 0, &[]), |input| match input {
        Input::Node {
            node,
            incoming,
            outgoing,
            ..
        } => Ok(vec![
            put(&node.id, "n", json!(node.name.chars().count())),
            put(&node.id, "edges", json!(incoming.len() + outgoing.len())),
        ]),
        _ => Err(Failure::error("not a node")),
    })
}

#[test]
fn run_with_empty_registry_is_run() {
    let root = tree("plain");
    let plain = egraph_engine::run(&Toy, &root).unwrap();
    let with = egraph_engine::run_with(&Toy, &root, &Registry::new()).unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(plain.graph, with.graph);
    assert_eq!(plain.view, with.view);
}

#[test]
fn node_annotator_sees_node_and_relations() {
    let graph = scan("node", &registry(vec![node_len()]));
    let layer = |id: &str| graph.annotations.nodes[id]["len"].clone();
    assert_eq!(layer("file:a.txt")["n"], json!(5));
    assert_eq!(layer("file:a.txt")["edges"], json!(1));
    assert_eq!(layer("file:b.txt")["edges"], json!(2));
    assert_eq!(graph.namespaces[0].name, "len");
    assert_eq!(graph.annotations.nodes.len(), 4);
}

#[test]
fn source_annotator_resolves_its_target_to_the_node() {
    let mut m = manifest("src", Scope::Source, 0, &[]);
    m.languages = vec!["txt".into()];
    let lines = probe(m, |input| match input {
        Input::Source { path, text } => Ok(vec![
            put(&format!("source:{path}"), "n", json!(text.len())),
            put("source:missing.txt", "n", json!(1)),
        ]),
        _ => Err(Failure::error("not a source")),
    });
    let graph = scan("source", &registry(vec![lines]));
    assert_eq!(graph.annotations.nodes["file:a.txt"]["src"]["n"], json!(8));
    let unresolved = graph
        .annotation_errors
        .iter()
        .filter(|e| e.kind == ErrorKind::Refused)
        .count();
    assert_eq!(unresolved, 1, "the same refusal from three sources is one record");
    assert_eq!(graph.annotation_errors[0].target.as_deref(), Some("source:missing.txt"));
}

#[test]
fn partition_and_graph_annotators_write_where_they_target() {
    let partition = probe(manifest("part", Scope::Partition, 0, &[]), |input| match input {
        Input::Partition { root, nodes, edges, .. } => Ok(vec![
            put(&root.id, "n", json!(nodes.len())),
            put(&root.id, "edges", json!(edges.len())),
        ]),
        _ => Err(Failure::error("not a partition")),
    });
    let whole = probe(manifest("whole", Scope::Graph, 0, &[]), |input| match input {
        Input::Graph { graph } => Ok(vec![put("graph", "nodes", json!(graph.nodes.len()))]),
        _ => Err(Failure::error("not the graph")),
    });
    let graph = scan("partition", &registry(vec![partition, whole]));
    assert_eq!(graph.annotations.nodes["root"]["part"]["n"], json!(4));
    assert_eq!(graph.annotations.nodes["root"]["part"]["edges"], json!(2));
    assert_eq!(graph.annotations.graph["whole"]["nodes"], json!(4));
}

#[test]
fn a_later_stage_reads_what_an_earlier_one_wrote() {
    let after = probe(manifest("after", Scope::Graph, 1, &["len"]), |input| match input {
        Input::Graph { graph } => Ok(vec![put(
            "graph",
            "seen",
            json!(
                graph
                    .annotations
                    .nodes
                    .values()
                    .filter(|l| l.contains_key("len"))
                    .count()
            ),
        )]),
        _ => Err(Failure::error("not the graph")),
    });
    let same = probe(manifest("same", Scope::Graph, 0, &[]), |input| match input {
        Input::Graph { graph } => Ok(vec![put("graph", "seen", json!(graph.annotations.nodes.len()))]),
        _ => Err(Failure::error("not the graph")),
    });
    let graph = scan("stages", &registry(vec![after, node_len(), same]));
    assert_eq!(graph.annotations.graph["after"]["seen"], json!(4));
    assert_eq!(graph.annotations.graph["same"]["seen"], json!(0));
}

#[test]
fn node_reads_carry_only_the_declared_namespaces() {
    let echo = probe(manifest("echo", Scope::Node, 1, &["len"]), |input| match input {
        Input::Node { node, reads, .. } => Ok(vec![put(
            &node.id,
            "n",
            json!(reads.keys().cloned().collect::<Vec<_>>().len()),
        )]),
        _ => Err(Failure::error("not a node")),
    });
    let graph = scan("reads", &registry(vec![node_len(), echo]));
    assert_eq!(graph.annotations.nodes["root"]["echo"]["n"], json!(1));
}

#[test]
fn a_second_writer_and_a_foreign_api_version_are_refused() {
    let mut registry = registry(vec![node_len()]);
    assert_eq!(registry.add(node_len()), Err(Refusal::Writer("len".into())));
    let mut foreign = manifest("old", Scope::Node, 0, &[]);
    foreign.api_version = API_VERSION + 1;
    let old = probe(foreign, |_| Ok(vec![]));
    assert!(matches!(registry.add(old), Err(Refusal::Version { found, .. }) if found == API_VERSION + 1));
    let mut early = manifest("early", Scope::Source, 0, &[]);
    early.mode = Mode::Job;
    assert!(matches!(
        registry.add(probe(early, |_| Ok(vec![]))),
        Err(Refusal::Source(_))
    ));
}

#[test]
fn a_panic_becomes_a_record_and_the_scan_completes() {
    let boom = probe(manifest("boom", Scope::Node, 0, &[]), |input| match input {
        Input::Node { node, .. } if node.id == "file:b.txt" => std::panic::panic_any("probe went off"),
        Input::Node { node, .. } => Ok(vec![put(&node.id, "n", json!(1))]),
        _ => Err(Failure::error("not a node")),
    });
    let graph = scan("panic", &registry(vec![boom, node_len()]));
    assert_eq!(graph.annotation_errors.len(), 1);
    assert_eq!(graph.annotation_errors[0].kind, ErrorKind::Panic);
    assert_eq!(graph.annotation_errors[0].namespace, "boom");
    assert!(graph.annotation_errors[0].message.contains("probe went off"));
    assert!(
        graph
            .annotations
            .nodes
            .values()
            .all(|layers| !layers.contains_key("boom"))
    );
    assert!(graph.annotations.nodes["root"].contains_key("len"));
}

#[test]
fn a_slow_annotator_is_a_timeout_record() {
    let slow = probe(manifest("slow", Scope::Graph, 0, &[]), |_| {
        std::thread::sleep(Duration::from_millis(60));
        Ok(vec![put("graph", "n", json!(1))])
    });
    let mut registry = Registry::new();
    registry.add_within(slow, Duration::from_millis(5)).unwrap();
    let graph = scan("timeout", &registry);
    assert_eq!(graph.annotation_errors[0].kind, ErrorKind::Timeout);
    assert!(graph.annotations.graph.is_empty());
}

#[test]
fn a_value_its_rollup_cannot_take_is_refused_alone() {
    let mixed = probe(manifest("mixed", Scope::Node, 0, &[]), |input| match input {
        Input::Node { node, .. } => Ok(vec![
            put(&node.id, "n", json!("text")),
            put(&node.id, "ok", json!(true)),
        ]),
        _ => Err(Failure::error("not a node")),
    });
    let graph = scan("rollup", &registry(vec![mixed]));
    assert_eq!(graph.annotation_errors.len(), 4);
    assert!(graph.annotation_errors.iter().all(|e| e.kind == ErrorKind::Refused));
    assert_eq!(graph.annotations.nodes["root"]["mixed"].len(), 1);
}

fn everything() -> Vec<Arc<dyn Annotator>> {
    let part = probe(manifest("part", Scope::Partition, 0, &[]), |input| match input {
        Input::Partition { root, nodes, .. } => Ok(vec![put(&root.id, "n", json!(nodes.len()))]),
        _ => Err(Failure::error("not a partition")),
    });
    let src = probe(manifest("src", Scope::Source, 0, &[]), |input| match input {
        Input::Source { path, text } => Ok(vec![put(&format!("source:{path}"), "n", json!(text.len()))]),
        _ => Err(Failure::error("not a source")),
    });
    vec![node_len(), part, src]
}

fn serialized(graph: &Graph) -> String {
    serde_json::to_string(graph).unwrap()
}

#[test]
fn the_output_depends_on_neither_threads_nor_registration_order() {
    let run = |threads: usize, reversed: bool| {
        let mut annotators = everything();
        annotators.reverse_if(reversed);
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| serialized(&scan("determinism", &registry(annotators))))
    };
    let one = run(1, false);
    assert_eq!(one, run(8, false));
    assert_eq!(one, run(3, true));
    assert_eq!(one, run(8, true));
}

trait ReverseIf {
    fn reverse_if(&mut self, reversed: bool);
}

impl<T> ReverseIf for Vec<T> {
    fn reverse_if(&mut self, reversed: bool) {
        if reversed {
            self.reverse();
        }
    }
}

#[test]
fn annotations_are_the_only_bytes_that_change() {
    let root = tree("bytes");
    let plain = egraph_engine::run(&Toy, &root).unwrap().graph;
    let annotated = egraph_engine::run_with(&Toy, &root, &registry(everything()))
        .unwrap()
        .graph;
    fs::remove_dir_all(&root).unwrap();
    let strip = |graph: &Graph| {
        let mut value = serde_json::to_value(graph).unwrap();
        for key in ["namespaces", "annotations", "annotationErrors"] {
            value.as_object_mut().unwrap().remove(key);
        }
        value
    };
    assert_eq!(strip(&plain), strip(&annotated));
    assert!(!annotated.annotations.is_empty());
}

/// A node annotator that writes the text it was handed, or `false` when it was handed none.
fn reader(name: &str, content: Content) -> Arc<dyn Annotator> {
    let mut m = manifest(name, Scope::Node, 0, &[]);
    m.content = content;
    probe(m, |input| match input {
        Input::Node { node, content, .. } => {
            Ok(vec![put(&node.id, "text", content.map_or(json!(false), |t| json!(t)))])
        }
        _ => Err(Failure::error("not a node")),
    })
}

#[test]
fn a_node_annotator_asking_for_content_reads_the_text_its_node_stands_for() {
    let graph = scan(
        "content",
        &registry(vec![reader("asks", Content::Node), reader("blind", Content::None)]),
    );
    let text = |id: &str, ns: &str| graph.annotations.nodes[id][ns]["text"].clone();
    assert_eq!(text("file:a.txt", "asks"), json!("one\ntwo\n"));
    assert_eq!(text("file:c.txt", "asks"), json!("p\nq\nr\n"));
    assert_eq!(text("root", "asks"), json!(false), "a node with no locator has no text");
    assert_eq!(
        text("file:a.txt", "blind"),
        json!(false),
        "content is handed only on demand"
    );
}

#[test]
fn a_manifest_says_content_only_when_it_asks() {
    let quiet = serde_json::to_value(manifest("quiet", Scope::Node, 0, &[])).unwrap();
    assert!(quiet.get("content").is_none());
    let mut asks = manifest("asks", Scope::Node, 0, &[]);
    asks.content = Content::Node;
    assert_eq!(serde_json::to_value(&asks).unwrap()["content"], json!("node"));
    let read: Manifest = serde_json::from_value(quiet).unwrap();
    assert_eq!(read.content, Content::None);
}
