//! Typed annotators through the engine's door, over the engine's toy domain: the same bytes as a raw annotator, the
//! manifest derived, every scope, failures recorded, batches in flight at once.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::unused_async_trait_impl,
    reason = "a failed scan or lookup is the test failing; toy counts are small; `async fn run` is the SDK's shape even when an analysis awaits nothing"
)]

use crate::{Declare, Identity, NodeAnnotator, NodeView, Typed, Values};
use engine::annotator::{API_VERSION, Annotator, Failure, Input, Scope};
use kernel::model::annotation::{Aggregation, ErrorKind};
use kernel::model::graph::Node;
use serde_json::json;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

crate::values! {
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

crate::values! {
    pub struct Count { n: u64 => Sum }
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
