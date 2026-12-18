//! Typed annotators through the engine's door, over the engine's toy domain: the same bytes as a raw annotator, the
//! manifest derived, every scope, failures recorded, batches in flight at once.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::unused_async_trait_impl,
    reason = "a failed scan or lookup is the test failing; toy counts are small; `async fn run` is the SDK's shape even when an analysis awaits nothing"
)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egraph_core::model::annotation::{Aggregation, ErrorKind, Namespace};
use egraph_core::model::graph::{Graph, Node};
use egraph_engine::annotator::{
    API_VERSION, Annotator, Cascade, Failure, Input, Manifest, Mode, Patch, Put, Registry, Scope,
};
use egraph_sdk::{
    Content, Declare, GraphAnnotator, Identity, NodeAnnotator, NodeView, PartitionAnnotator, PartitionView,
    SourceAnnotator, SourceView, Targets, Typed, Values,
};
use serde_json::json;
use toy::scan;

#[path = "../../engine/tests/support/toy.rs"]
mod toy;

egraph_sdk::values! {
    /// What `Length` writes.
    pub struct Length {
        n: u64 => Sum,
        edges: u64 => Max,
        note: Option<String>,
    }
}

struct Lengths;

impl Declare for Lengths {
    type Values = Length;

    fn identity(&self) -> Identity {
        Identity::new("len", "1", "probe:len@1")
    }
}

impl NodeAnnotator for Lengths {
    async fn run(&self, view: NodeView<'_>) -> Result<Option<Length>, Failure> {
        Ok(Some(Length {
            n: view.node.name.chars().count() as u64,
            edges: (view.incoming.len() + view.outgoing.len()) as u64,
            note: None,
        }))
    }
}

/// The same analysis written against the raw trait, by hand.
struct Raw(Manifest);

impl Annotator for Raw {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        let Input::Node {
            node,
            incoming,
            outgoing,
            ..
        } = input
        else {
            return Err(Failure::error("not a node"));
        };
        let put = |key: &str, value| Put {
            target: node.id.clone(),
            key: key.into(),
            value,
        };
        Ok(vec![
            put("n", json!(node.name.chars().count())),
            put("edges", json!(incoming.len() + outgoing.len())),
        ])
    }
}

fn registry(annotators: Vec<Arc<dyn Annotator>>) -> Registry {
    let mut registry = Registry::new();
    for annotator in annotators {
        registry.add(annotator).unwrap();
    }
    registry
}

fn typed<A: Annotator + 'static>(annotator: std::io::Result<A>) -> Arc<dyn Annotator> {
    Arc::new(annotator.unwrap())
}

#[test]
fn a_typed_annotator_writes_the_same_graph_as_its_raw_twin() {
    let raw = Manifest {
        namespace: Namespace {
            name: "len".into(),
            version: "1".into(),
            provenance: "probe:len@1".into(),
            rollup: BTreeMap::from([("edges".into(), Aggregation::Max), ("n".into(), Aggregation::Sum)]),
            schema: None,
        },
        scope: Scope::Node,
        mode: Mode::Direct,
        stage: 0,
        reads: vec![],
        languages: vec![],
        content: Content::None,
        cascade: Cascade::None,
        api_version: API_VERSION,
    };
    let ours = scan("sdk-twin", &registry(vec![typed(Typed::node(Lengths))]));
    let theirs = scan("sdk-twin", &registry(vec![Arc::new(Raw(raw))]));
    assert_eq!(
        serde_json::to_string(&ours).unwrap(),
        serde_json::to_string(&theirs).unwrap()
    );
}

#[test]
fn the_manifest_is_derived_from_the_declaration() {
    let annotator = Typed::node(Lengths).unwrap();
    let manifest = annotator.manifest();
    assert_eq!(manifest.scope, Scope::Node);
    assert_eq!(manifest.api_version, API_VERSION);
    assert_eq!(manifest.namespace.name, "len");
    assert_eq!(
        manifest.namespace.rollup,
        BTreeMap::from([("edges".into(), Aggregation::Max), ("n".into(), Aggregation::Sum)])
    );
    assert_eq!(Length::rollup().len(), 2, "a key without `=>` has no roll-up");
}

#[test]
fn a_none_field_writes_nothing_and_a_some_field_writes_its_value() {
    let value = Length {
        n: 1,
        edges: 2,
        note: Some("x".into()),
    };
    let keys: Vec<_> = value.values().unwrap().into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["n", "edges", "note"]);
    let graph = scan("sdk-none", &registry(vec![typed(Typed::node(Lengths))]));
    assert!(!graph.annotations.nodes["root"]["len"].contains_key("note"));
}

egraph_sdk::values! {
    pub struct Count { n: u64 => Sum }
}

struct Bytes;

impl Declare for Bytes {
    type Values = Count;

    fn identity(&self) -> Identity {
        Identity::new("bytes", "1", "probe:bytes@1")
    }

    fn languages(&self) -> Vec<String> {
        vec!["txt".into()]
    }
}

impl SourceAnnotator for Bytes {
    async fn run(&self, source: SourceView<'_>) -> Result<Option<Count>, Failure> {
        Ok(Some(Count {
            n: source.text.len() as u64,
        }))
    }
}

struct Subtree;

impl Declare for Subtree {
    type Values = Count;

    fn identity(&self) -> Identity {
        Identity::new("part", "1", "probe:part@1")
    }
}

impl PartitionAnnotator for Subtree {
    async fn run(&self, view: PartitionView<'_>) -> Result<Targets<Count>, Failure> {
        Ok(Targets::from([(
            view.root.id.clone(),
            Count {
                n: view.nodes.len() as u64,
            },
        )]))
    }
}

struct Whole;

impl Declare for Whole {
    type Values = Count;

    fn identity(&self) -> Identity {
        Identity::new("whole", "1", "probe:whole@1")
    }
}

impl GraphAnnotator for Whole {
    async fn run(&self, graph: &Graph) -> Result<Targets<Count>, Failure> {
        Ok(Targets::from([(
            "graph".to_owned(),
            Count {
                n: graph.nodes.len() as u64,
            },
        )]))
    }
}

#[test]
fn every_scope_writes_where_it_targets() {
    let graph = scan(
        "sdk-scopes",
        &registry(vec![
            typed(Typed::source(Bytes)),
            typed(Typed::partition(Subtree)),
            typed(Typed::graph(Whole)),
        ]),
    );
    assert_eq!(graph.annotations.nodes["file:a.txt"]["bytes"]["n"], json!(8));
    assert_eq!(graph.annotations.nodes["root"]["part"]["n"], json!(4));
    assert_eq!(graph.annotations.graph["whole"]["n"], json!(4));
}

struct Refuses;

impl Declare for Refuses {
    type Values = Count;

    fn identity(&self) -> Identity {
        Identity::new("refuses", "1", "probe:refuses@1")
    }
}

impl NodeAnnotator for Refuses {
    async fn run(&self, _view: NodeView<'_>) -> Result<Option<Count>, Failure> {
        Err(Failure::error("no"))
    }
}

#[test]
fn a_failed_run_is_a_record_and_the_scan_goes_on() {
    let graph = scan("sdk-fail", &registry(vec![typed(Typed::node(Refuses))]));
    assert_eq!(graph.annotation_errors.len(), 1);
    assert_eq!(graph.annotation_errors[0].kind, ErrorKind::Error);
    assert_eq!(graph.annotation_errors[0].namespace, "refuses");
    assert_eq!(graph.nodes.len(), 4);
}

#[test]
fn an_input_of_another_scope_is_refused() {
    let annotator = Typed::node(Lengths).unwrap();
    let error = annotator
        .run(&Input::Source {
            path: "a.txt",
            text: "",
        })
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Error);
}

const NAP: Duration = Duration::from_millis(100);

struct Sleeper;

impl Declare for Sleeper {
    type Values = Count;

    fn identity(&self) -> Identity {
        Identity::new("sleep", "1", "probe:sleep@1")
    }
}

impl NodeAnnotator for Sleeper {
    async fn run(&self, _view: NodeView<'_>) -> Result<Option<Count>, Failure> {
        tokio::time::sleep(NAP).await;
        Ok(Some(Count { n: 1 }))
    }
}

#[test]
fn a_batch_runs_its_calls_at_once() {
    let annotator = Typed::node(Sleeper).unwrap();
    let nodes: Vec<Node> = (0..16)
        .map(|i| {
            serde_json::from_value(json!({ "id": format!("n{i}"), "label": "U", "name": format!("n{i}") })).unwrap()
        })
        .collect();
    let inputs: Vec<Input<'_>> = nodes
        .iter()
        .map(|node| Input::Node {
            node,
            ancestors: vec![],
            incoming: vec![],
            outgoing: vec![],
            reads: BTreeMap::new(),
            content: None,
            below: BTreeMap::new(),
        })
        .collect();
    let started = Instant::now();
    let patch = annotator.run_batch(&inputs).unwrap();
    let took = started.elapsed();
    assert_eq!(patch.len(), 16);
    assert!(
        took < NAP * 3,
        "16 naps of {NAP:?} took {took:?}: sequential, not concurrent"
    );
}

egraph_sdk::values! {
    pub struct Said { text: Option<String> }
}

struct Reads(Content);

impl Declare for Reads {
    type Values = Said;

    fn identity(&self) -> Identity {
        Identity::new("said", "1", "probe:said@1")
    }

    fn content(&self) -> Content {
        self.0
    }
}

impl NodeAnnotator for Reads {
    async fn run(&self, view: NodeView<'_>) -> Result<Option<Said>, Failure> {
        Ok(Some(Said {
            text: view.content.map(str::to_owned),
        }))
    }
}

#[test]
fn a_typed_annotator_declaring_content_reads_its_node_text() {
    let asks = Typed::node(Reads(Content::Node)).unwrap();
    assert_eq!(asks.manifest().content, Content::Node);
    let graph = scan("sdk-content", &registry(vec![Arc::new(asks)]));
    assert_eq!(graph.annotations.nodes["file:b.txt"]["said"]["text"], json!("x\n"));
    let graph = scan("sdk-blind", &registry(vec![typed(Typed::node(Reads(Content::None)))]));
    let blind = graph
        .annotations
        .nodes
        .get("file:b.txt")
        .and_then(|layers| layers.get("said"));
    assert!(
        blind.is_none_or(|said| !said.contains_key("text")),
        "content is handed only on demand"
    );
}

egraph_sdk::values! {
    pub struct Size { n: u64 => Sum }
}

struct Cascading;

impl Declare for Cascading {
    type Values = Size;

    fn identity(&self) -> Identity {
        Identity::new("size", "1", "probe:size@1")
    }

    fn cascade(&self) -> Cascade {
        Cascade::Up
    }
}

impl NodeAnnotator for Cascading {
    async fn run(&self, view: NodeView<'_>) -> Result<Option<Size>, Failure> {
        Ok(Some(Size {
            n: 1 + view.below.values().filter_map(|v| v["n"].as_u64()).sum::<u64>(),
        }))
    }
}

#[test]
fn a_typed_cascade_annotator_reads_what_it_wrote_below() {
    let annotator = Typed::node(Cascading).unwrap();
    assert_eq!(annotator.manifest().cascade, Cascade::Up);
    let graph = scan("sdk-cascade", &registry(vec![Arc::new(annotator)]));
    let n = |id: &str| graph.annotations.nodes[id]["size"]["n"].clone();
    assert_eq!((n("root"), n("file:a.txt")), (json!(4), json!(1)));
    let lone = Typed::node(Lengths).unwrap();
    assert_eq!(lone.manifest().cascade, Cascade::None);
}
