//! A job over a slice of the graph, with the content of its nodes: only the slice is written, content is exact, a file
//! that changed since the scan gives none and says so. Probes only.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use crate::exec::Exec;
use crate::state::{Aim, JobId, Spec};
use engine::annotator::{API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Put, Scope};
use engine::tuning::Tuning;
use kernel::model::annotation::{Depth, Namespace};
use kernel::model::graph::Graph;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

const M: &str = "def one():\n    return 1\n\ndef two():\n    return 2\n";

const N: &str = "def three():\n    return 3\n";

/// Every node it reaches gets `seen`; those handed text get `text` too.
struct Reader {
    manifest: Manifest,
}

impl Annotator for Reader {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        match input {
            Input::Node { node, content, .. } => Ok([("seen", Some(json!(1))), ("text", content.map(|t| json!(t)))]
                .into_iter()
                .filter_map(|(key, value)| {
                    Some(Put {
                        target: node.id.clone(),
                        key: key.into(),
                        value: value?,
                    })
                })
                .collect()),
            _ => Err(Failure::error("not a node")),
        }
    }
}

fn reader(content: Content) -> Arc<dyn Annotator> {
    Arc::new(Reader {
        manifest: Manifest {
            namespace: Namespace {
                name: "probe.reader".into(),
                version: "1".into(),
                provenance: "probe:reader@1".into(),
                rollup: BTreeMap::new(),
                schema: None,
            },
            scope: Scope::Node,
            mode: Mode::Job,
            stage: 0,
            reads: vec![],
            languages: vec![],
            content,
            cascade: Cascade::None,
            api_version: API_VERSION,
        },
    })
}

fn range(text: &str, piece: &str) -> serde_json::Value {
    let start = text.find(piece).unwrap();
    json!({ "start": start, "end": start + piece.len() })
}

fn graph() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "m", "label": "File", "name": "m",
              "source": { "uri": "m.py", "hash": kernel::hash::sha256(M.as_bytes()) } },
            { "id": "m.one", "label": "Fn", "name": "one", "parent": "m",
              "source": { "uri": "m.py", "range": range(M, "def one():\n    return 1\n") } },
            { "id": "m.two", "label": "Fn", "name": "two", "parent": "m",
              "source": { "uri": "m.py", "range": range(M, "def two():\n    return 2\n") } },
            { "id": "n", "label": "File", "name": "n",
              "source": { "uri": "n.py", "hash": kernel::hash::sha256(N.as_bytes()) } },
            { "id": "n.three", "label": "Fn", "name": "three", "parent": "n",
              "source": { "uri": "n.py", "range": range(N, "def three():\n    return 3\n") } }
        ],
        "edges": [{ "from": "n.three", "to": "m.one", "label": "calls" }]
    }))
    .unwrap()
}

fn spec(annotator: &dyn Annotator, node: Option<&str>, depth: Option<Depth>, root: Option<&PathBuf>) -> Spec {
    Spec::annotate(
        PathBuf::new(),
        kernel::digest(&graph()),
        annotator.manifest().clone(),
        None,
        Aim {
            node: node.map(str::to_owned),
            depth,
            root: root.cloned(),
        },
        Tuning::default(),
    )
}

fn run(annotator: &Arc<dyn Annotator>, spec: &Spec) -> kernel::model::annotation::Document {
    Exec::run(&graph(), Arc::clone(annotator), spec, &|_| ())
        .unwrap()
        .document
}

#[test]
fn a_job_over_a_subtree_writes_only_its_nodes() {
    let annotator = reader(Content::None);
    let document = run(&annotator, &spec(&*annotator, Some("m"), Some(Depth::Subtree), None));
    let written: Vec<&str> = document.nodes.keys().map(String::as_str).collect();
    assert_eq!(written, ["m", "m.one", "m.two"]);
    assert_eq!(
        document.digest,
        Some(kernel::digest(&graph())),
        "stamped with the whole graph's digest"
    );
    kernel::merge(graph(), &[document]).unwrap();
}

#[test]
fn a_job_over_a_node_writes_that_node_alone() {
    let annotator = reader(Content::None);
    let document = run(&annotator, &spec(&*annotator, Some("m"), Some(Depth::Node), None));
    assert_eq!(document.nodes.keys().collect::<Vec<_>>(), ["m"]);
}

#[test]
fn a_node_the_graph_lacks_fails_the_job() {
    let annotator = reader(Content::None);
    let refused = Exec::run(
        &graph(),
        Arc::clone(&annotator),
        &spec(&*annotator, Some("zz"), None, None),
        &|_| (),
    );
    assert!(refused.err().unwrap().to_string().contains("zz"));
}

#[test]
fn a_job_asking_for_content_without_a_root_says_so() {
    let annotator = reader(Content::Node);
    let document = run(&annotator, &spec(&*annotator, None, None, None));
    assert!(document.nodes.values().all(|layer| !layer.contains_key("text")));
    assert!(document.errors.iter().any(|e| e.message.contains("root")));
}

#[test]
fn a_whole_graph_job_keeps_the_id_it_always_had() {
    let annotator = reader(Content::None);
    let whole = spec(&*annotator, None, None, None);
    assert_eq!(JobId::of(&whole.manifest, &whole.digest).as_str(), GOLDEN);
    assert_eq!(JobId::for_spec(&whole), JobId::of(&whole.manifest, &whole.digest));
}

const GOLDEN: &str = "6b156397487a185fd0cda8ed9173bba796f09d0d182c066e46da87b28c163907";
