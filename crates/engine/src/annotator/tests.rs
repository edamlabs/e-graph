//! The mechanism end to end over a toy domain: annotators exist here only as probes, never in the engine.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss,
    reason = "a failed write or lookup is the test failing; a toy line count fits a float"
)]

use crate::annotator::{
    API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Put, Refusal, Registry, Scope,
};
use kernel::model::annotation::{Aggregation, Namespace};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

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
fn a_manifest_says_content_only_when_it_asks() {
    let quiet = serde_json::to_value(manifest("quiet", Scope::Node, 0, &[])).unwrap();
    assert!(quiet.get("content").is_none());
    let mut asks = manifest("asks", Scope::Node, 0, &[]);
    asks.content = Content::Node;
    assert_eq!(serde_json::to_value(&asks).unwrap()["content"], json!("node"));
    let read: Manifest = serde_json::from_value(quiet).unwrap();
    assert_eq!(read.content, Content::None);
}
