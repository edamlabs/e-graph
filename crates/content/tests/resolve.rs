//! The resolver: a node answers the text its locator names, `stale` when the file changed, `missing` when it is gone,
//! and each file is opened once per request.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed write, parse or lookup is the test failing"
)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egraph_content::file::FilePort;
use egraph_content::port::Port;
use egraph_content::resolver::Resolver;
use egraph_core::hash::sha256;
use egraph_core::lookup::Lookup;
use egraph_core::model::annotation::Depth;
use egraph_core::model::graph::Graph;
use egraph_core::model::view::View;
use serde_json::{Value, json};

const SOURCE: &str = "fn a() {}\nfn ñ() { 1 }\n";

fn view() -> View {
    serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "M": "container", "F": "unit", "N": "element" },
        "strategy": { "type": "containment" }
    }))
    .unwrap()
}

/// `m` ⊃ `f` (the file, which holds the digest) ⊃ `a`, `n` (two functions of it, which find it by uri); `gone` is a
/// file nobody wrote; `m` carries no locator.
fn graph(hash: &str) -> Graph {
    let at = SOURCE.find("fn ñ").unwrap();
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "m", "label": "M", "name": "m" },
            { "id": "f", "label": "F", "name": "lib.rs", "parent": "m",
              "source": { "uri": "lib.rs", "hash": hash } },
            { "id": "a", "label": "N", "name": "a", "parent": "f",
              "source": { "uri": "lib.rs", "range": { "line": 1, "start": 0, "end": 9 } } },
            { "id": "n", "label": "N", "name": "ñ", "parent": "f",
              "source": { "uri": "lib.rs", "range": { "line": 2, "start": at, "end": SOURCE.len() - 1 } } },
            { "id": "gone", "label": "F", "name": "gone.rs", "parent": "m",
              "source": { "uri": "gone.rs", "hash": hash } }
        ],
        "edges": []
    }))
    .unwrap()
}

/// A directory holding `lib.rs`, removed when dropped.
struct Root(PathBuf);

impl Root {
    fn with(name: &str, text: &str) -> Self {
        let root = std::env::temp_dir().join(format!("egraph-content-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("lib.rs"), text).unwrap();
        Self(root)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn answer(root: &Root, hash: &str, node: &str, depth: Depth) -> Value {
    let lookup = Lookup::build(graph(hash), &view()).unwrap();
    let resolver = Resolver::new().with("file", FilePort::rooted(&root.0).unwrap());
    serde_json::to_value(resolver.resolve(&lookup, &[node], depth).unwrap()).unwrap()
}

/// A port that counts each read and serves one text for every uri.
struct Counting(Arc<AtomicUsize>);

impl Port for Counting {
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(SOURCE.as_bytes().to_vec())
    }
}

#[test]
fn a_function_answers_the_bytes_of_its_range() {
    let root = Root::with("text", SOURCE);
    let content = answer(&root, &sha256(SOURCE.as_bytes()), "n", Depth::Node);
    let at = SOURCE.find("fn ñ").unwrap();
    assert_eq!(
        content,
        json!({ "n": { "uri": "lib.rs", "start": at, "end": SOURCE.len() - 1, "text": "fn ñ() { 1 }" } })
    );
}

#[test]
fn a_file_answers_the_whole_of_its_text() {
    let root = Root::with("whole", SOURCE);
    let content = answer(&root, &sha256(SOURCE.as_bytes()), "f", Depth::Node);
    assert_eq!(
        content,
        json!({ "f": { "uri": "lib.rs", "start": 0, "end": SOURCE.len(), "text": SOURCE } })
    );
}

#[test]
fn a_changed_file_answers_stale_never_text() {
    let root = Root::with("stale", &format!("{SOURCE}// edited\n"));
    let content = answer(&root, &sha256(SOURCE.as_bytes()), "f", Depth::Subtree);
    assert_eq!(
        content,
        json!({
            "f": { "uri": "lib.rs", "state": "stale" },
            "a": { "uri": "lib.rs", "state": "stale" },
            "n": { "uri": "lib.rs", "state": "stale" }
        })
    );
}

#[test]
fn a_function_asked_alone_is_checked_against_the_digest_of_its_file() {
    let root = Root::with("alone", &format!("{SOURCE}// edited\n"));
    let content = answer(&root, &sha256(SOURCE.as_bytes()), "n", Depth::Node);
    assert_eq!(content, json!({ "n": { "uri": "lib.rs", "state": "stale" } }));
}

#[test]
fn a_function_whose_file_has_no_node_is_not_checked() {
    let root = Root::with("orphan", &format!("{SOURCE}// edited\n"));
    let mut graph = graph("x");
    graph.nodes[1].source = None;
    let lookup = Lookup::build(graph, &view()).unwrap();
    let resolver = Resolver::new().with("file", FilePort::rooted(&root.0).unwrap());
    let content = serde_json::to_value(resolver.resolve(&lookup, &["a"], Depth::Node).unwrap()).unwrap();
    assert_eq!(
        content,
        json!({ "a": { "uri": "lib.rs", "start": 0, "end": 9, "text": "fn a() {}" } })
    );
}

#[test]
fn a_file_that_is_gone_answers_missing() {
    let root = Root::with("gone", SOURCE);
    let content = answer(&root, &sha256(SOURCE.as_bytes()), "gone", Depth::Node);
    assert_eq!(content, json!({ "gone": { "uri": "gone.rs", "state": "missing" } }));
}

#[test]
fn a_node_without_a_locator_is_absent_and_a_subtree_keeps_only_those_with_one() {
    let root = Root::with("absent", SOURCE);
    let hash = sha256(SOURCE.as_bytes());
    assert_eq!(answer(&root, &hash, "m", Depth::Node), json!({}));
    let keys = |content: Value| content.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(answer(&root, &hash, "m", Depth::Subtree)), ["a", "f", "gone", "n"]);
}

#[test]
fn a_subtree_opens_each_file_once() {
    let reads = Arc::new(AtomicUsize::new(0));
    let lookup = Lookup::build(graph(&sha256(SOURCE.as_bytes())), &view()).unwrap();
    let resolver = Resolver::new().with("file", Counting(Arc::clone(&reads)));
    let content = resolver.resolve(&lookup, &["f", "m"], Depth::Subtree).unwrap();
    assert_eq!(content.len(), 4);
    assert_eq!(reads.load(Ordering::SeqCst), 2, "lib.rs and gone.rs, once each");
}

#[test]
fn an_unknown_node_is_refused_with_its_code() {
    let root = Root::with("unknown", SOURCE);
    let lookup = Lookup::build(graph("x"), &view()).unwrap();
    let resolver = Resolver::new().with("file", FilePort::rooted(&root.0).unwrap());
    let error = resolver.resolve(&lookup, &["nope"], Depth::Node).unwrap_err();
    assert_eq!(error.code.as_str(), "unknown-node");
}

#[test]
fn a_uri_leaving_the_root_is_missing_not_read() {
    let root = Root::with("escape", SOURCE);
    let outside = root.0.with_extension("secret");
    fs::write(&outside, "secret").unwrap();
    let name = outside.file_name().unwrap().to_str().unwrap().to_owned();
    let mut graph = graph("x");
    graph.nodes[4].source = Some(json!({ "uri": format!("../{name}") }));
    let lookup = Lookup::build(graph, &view()).unwrap();
    let resolver = Resolver::new().with("file", FilePort::rooted(&root.0).unwrap());
    let content = resolver.resolve(&lookup, &["gone"], Depth::Node).unwrap();
    fs::remove_file(&outside).unwrap();
    assert_eq!(
        serde_json::to_value(content).unwrap(),
        json!({ "gone": { "uri": format!("../{name}"), "state": "missing" } })
    );
}

#[test]
fn a_scheme_nobody_serves_is_missing() {
    let root = Root::with("scheme", SOURCE);
    let mut graph = graph("x");
    graph.nodes[4].source = Some(json!({ "uri": "s3://bucket/key" }));
    let lookup = Lookup::build(graph, &view()).unwrap();
    let resolver = Resolver::new().with("file", FilePort::rooted(&root.0).unwrap());
    let content = resolver.resolve(&lookup, &["gone"], Depth::Node).unwrap();
    assert_eq!(
        serde_json::to_value(content).unwrap(),
        json!({ "gone": { "uri": "s3://bucket/key", "state": "missing" } })
    );
}
