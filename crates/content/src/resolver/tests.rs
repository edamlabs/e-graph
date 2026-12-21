//! The resolver: a node answers the text its locator names, `stale` when the file changed, `missing` when it is gone,
//! and each file is opened once per request.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed write, parse or lookup is the test failing"
)]

use crate::port::Port;
use crate::resolver::Resolver;
use kernel::hash::sha256;
use kernel::lookup::Lookup;
use kernel::model::annotation::Depth;
use kernel::model::graph::Graph;
use kernel::model::view::View;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// A port that counts each read and serves one text for every uri.
struct Counting(Arc<AtomicUsize>);

impl Port for Counting {
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(SOURCE.as_bytes().to_vec())
    }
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
