//! Tuning and cascade over a tree the test builds: levels run deepest first, results never depend on the spread.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use egraph_core::model::annotation::{Aggregation, Annotations, ErrorKind, Namespace};
use egraph_core::model::graph::{Graph, Node};
use egraph_engine::annotator::{
    API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Put, Refusal, Registry, Scope,
};
use egraph_engine::config::Config;
use egraph_engine::schedule::Schedule;
use egraph_engine::tuning::Tuning;
use serde_json::json;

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

fn manifest(name: &str, scope: Scope, cascade: Cascade) -> Manifest {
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
        stage: 0,
        reads: vec![],
        languages: vec![],
        content: Content::None,
        cascade,
        api_version: API_VERSION,
    }
}

fn probe(
    m: Manifest,
    body: impl Fn(&Input<'_>) -> Result<Patch, Failure> + Send + Sync + 'static,
) -> Arc<dyn Annotator> {
    Arc::new(Probe {
        manifest: m,
        body: Box::new(body),
    })
}

fn registry(annotator: Arc<dyn Annotator>) -> Registry {
    let mut registry = Registry::new();
    registry.add(annotator).unwrap();
    registry
}

fn node(id: &str, parent: Option<&str>) -> Node {
    Node {
        id: id.into(),
        label: "N".into(),
        name: id.into(),
        parent: parent.map(Into::into),
        metrics: BTreeMap::new(),
        props: None,
        source: None,
        traits: BTreeMap::new(),
    }
}

fn graph(nodes: Vec<Node>) -> Graph {
    Graph {
        schema: "graph/0.1".into(),
        domain: None,
        title: None,
        nodes,
        edges: vec![],
        signals: vec![],
        intrinsics: None,
        namespaces: vec![],
        annotations: Annotations::default(),
        annotation_errors: vec![],
    }
}

/// A ternary tree of `size` nodes: node `i` hangs from `(i - 1) / 3`.
fn tree(size: usize) -> Graph {
    graph(
        (0..size)
            .map(|i| {
                node(
                    &format!("n{i}"),
                    (i > 0).then(|| format!("n{}", (i - 1) / 3)).as_deref(),
                )
            })
            .collect(),
    )
}

/// What a parent's input hands: the sum of its children's `n`, `1` for itself.
fn subtree_sum() -> Arc<dyn Annotator> {
    probe(manifest("sub", Scope::Node, Cascade::Up), |input| match input {
        Input::Node { node, below, .. } => Ok(vec![Put {
            target: node.id.clone(),
            key: "n".into(),
            value: json!(1 + below.values().map(|v| v["n"].as_u64().unwrap()).sum::<u64>()),
        }]),
        _ => Err(Failure::error("not a node")),
    })
}

fn run(graph: Graph, annotator: Arc<dyn Annotator>, tuning: Tuning) -> Graph {
    let registry = registry(annotator);
    Schedule::new(&registry, Mode::Direct)
        .tuned(tuning)
        .run(graph, Vec::new(), &|_| ())
        .unwrap()
        .graph
}

fn size_of(at: usize, size: usize) -> u64 {
    1 + (3 * at + 1..=3 * at + 3)
        .filter(|&c| c < size)
        .map(|c| size_of(c, size))
        .sum::<u64>()
}

#[test]
fn a_cascade_parent_sees_exactly_its_childrens_values() {
    let done = run(tree(200), subtree_sum(), Tuning::default());
    (0..200).for_each(|i| {
        assert_eq!(
            done.annotations.nodes[&format!("n{i}")]["sub"]["n"],
            json!(size_of(i, 200)),
            "n{i} holds its subtree size"
        );
    });
    assert_eq!(done.annotation_errors, vec![]);
}

#[test]
fn a_cascade_result_does_not_depend_on_workers_or_batch() {
    let bytes = |tuning: Tuning| serde_json::to_string(&run(tree(200), subtree_sum(), tuning)).unwrap();
    let base = bytes(Tuning {
        workers: 1,
        batch: 1,
        ..Tuning::default()
    });
    for (workers, batch) in [(16, 256), (16, 1), (1, 256), (0, 7), (3, 1000)] {
        assert_eq!(
            base,
            bytes(Tuning {
                workers,
                batch,
                ..Tuning::default()
            }),
            "workers {workers}, batch {batch}"
        );
    }
}

#[test]
fn nodes_inside_a_containment_cycle_are_their_own_roots() {
    let g = graph(vec![
        node("a", Some("b")),
        node("b", Some("a")),
        node("c", Some("a")),
        node("r", None),
        node("k", Some("r")),
    ]);
    let done = run(g, subtree_sum(), Tuning::default());
    let n = |id: &str| done.annotations.nodes[id]["sub"]["n"].clone();
    assert_eq!((n("a"), n("b"), n("c")), (json!(1), json!(1), json!(1)));
    assert_eq!((n("r"), n("k")), (json!(2), json!(1)));
}

#[test]
fn a_cascade_failure_discards_every_value_of_the_annotator() {
    let failing = probe(manifest("sub", Scope::Node, Cascade::Up), |input| match input {
        Input::Node { node, .. } if node.id == "n40" => Err(Failure::error("n40 broke")),
        Input::Node { node, .. } => Ok(vec![Put {
            target: node.id.clone(),
            key: "n".into(),
            value: json!(1),
        }]),
        _ => Err(Failure::error("not a node")),
    });
    let done = run(tree(200), failing, Tuning::default());
    assert!(done.annotations.nodes.is_empty());
    assert_eq!(done.annotation_errors.len(), 1);
    assert_eq!(done.annotation_errors[0].kind, ErrorKind::Error);
}

#[test]
fn a_run_never_uses_more_threads_than_its_workers() {
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (l, p) = (live.clone(), peak.clone());
    let slow = probe(manifest("slow", Scope::Node, Cascade::None), move |_| {
        p.fetch_max(l.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(3));
        l.fetch_sub(1, Ordering::SeqCst);
        Ok(vec![])
    });
    run(
        tree(120),
        slow,
        Tuning {
            workers: 2,
            batch: 1,
            ..Tuning::default()
        },
    );
    let peak = peak.load(Ordering::SeqCst);
    assert!((1..=2).contains(&peak), "peak {peak}");
}

#[test]
fn a_default_tuning_is_what_the_engine_always_did() {
    let t = Tuning::default();
    assert_eq!((t.batch, t.workers), (256, 0));
    assert_eq!((t.batch_of(0), t.batch_of(4), t.batch_of(1_000_000)), (256, 256, 256));
    let two = Tuning { workers: 2, ..t };
    assert_eq!(
        (two.batch_of(10), two.batch_of(100), two.batch_of(10_000)),
        (5, 50, 256)
    );
}

#[test]
fn a_config_may_carry_a_tuning_and_a_missing_one_is_the_default() {
    let bare = Config::parse("").unwrap();
    assert_eq!(bare.tuning, Tuning::default());
    let tuned = Config::parse("[tuning]\nbatch = 32\nworkers = 4\n").unwrap();
    assert_eq!(
        tuned.tuning,
        Tuning {
            batch: 32,
            workers: 4,
            ..Tuning::default()
        }
    );
    assert!(Config::parse("[tuning]\nspeed = 1\n").is_err());
}

#[test]
fn cascade_belongs_to_the_node_scope_and_the_manifest_says_it_only_when_up() {
    let mut registry = Registry::new();
    for scope in [Scope::Source, Scope::Partition, Scope::Graph] {
        let refused = registry.add(probe(manifest("x", scope, Cascade::Up), |_| Ok(vec![])));
        assert_eq!(refused, Err(Refusal::Cascade("x".into())), "{scope:?}");
    }
    let none = serde_json::to_value(manifest("q", Scope::Node, Cascade::None)).unwrap();
    assert!(none.get("cascade").is_none());
    assert_eq!(
        serde_json::to_value(manifest("q", Scope::Node, Cascade::Up)).unwrap()["cascade"],
        json!("up")
    );
    let read: Manifest = serde_json::from_value(none).unwrap();
    assert_eq!(read.cascade, Cascade::None);
}
