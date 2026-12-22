#![allow(clippy::unwrap_used, reason = "a missing node is the test failing")]

use kernel::model::graph::Node;
use serde_json::json;

use crate::facts::{Content, Count, Facts};
use crate::model::{Entry, Tree};

fn text(bytes: u64, lines: u64, tokens: u64, language: Option<&str>) -> Facts {
    Facts {
        bytes,
        format: None,
        content: Content::Text {
            lines,
            tokens,
            language: language.map(str::to_owned),
        },
    }
}

fn tree() -> Tree {
    Tree {
        title: "root".to_owned(),
        dirs: ["", "a", "a/b", "empty"].map(str::to_owned).to_vec(),
        files: vec![
            Entry {
                path: "a/b/main.rs".to_owned(),
                hash: "h1".to_owned(),
                facts: text(120, 7, 31, Some("Rust")),
            },
            Entry {
                path: "logo.png".to_owned(),
                hash: "h2".to_owned(),
                facts: Facts {
                    bytes: 4096,
                    format: Some("image/png".to_owned()),
                    content: Content::Binary,
                },
            },
            Entry {
                path: "a/odd#units".to_owned(),
                hash: "h3".to_owned(),
                facts: text(3, 1, 1, None),
            },
        ],
        count: Count::O200k,
    }
}

fn node<'a>(nodes: &'a [Node], id: &str) -> &'a Node {
    nodes.iter().find(|n| n.id == id).unwrap()
}

#[test]
fn every_directory_is_a_container_under_its_parent_the_root_named_by_the_title() {
    let graph = tree().graph();
    let root = node(&graph.nodes, "dir:");
    assert_eq!(
        (root.label.as_str(), root.name.as_str(), root.parent.as_deref()),
        ("Directory", "root", None)
    );
    assert_eq!(node(&graph.nodes, "dir:a/b").parent.as_deref(), Some("dir:a"));
    assert_eq!(node(&graph.nodes, "dir:a/b").name, "b");
    assert_eq!(node(&graph.nodes, "dir:empty").parent.as_deref(), Some("dir:"));
}

#[test]
fn a_text_file_carries_bytes_lines_tokens_and_its_language() {
    let graph = tree().graph();
    let file = node(&graph.nodes, "file:a/b/main.rs");
    assert_eq!(
        (file.label.as_str(), file.name.as_str(), file.parent.as_deref()),
        ("File", "main.rs", Some("dir:a/b"))
    );
    assert_eq!(file.metrics.get("bytes"), Some(&120.0));
    assert_eq!(file.metrics.get("lines"), Some(&7.0));
    assert_eq!(file.metrics.get("tokens"), Some(&31.0));
    assert_eq!(file.traits.get("kind"), Some(&json!("text")));
    assert_eq!(file.traits.get("language"), Some(&json!("Rust")));
    assert_eq!(file.source, Some(json!({ "uri": "a/b/main.rs", "hash": "h1" })));
}

#[test]
fn a_binary_file_carries_its_bytes_and_format_and_no_lines_or_tokens() {
    let graph = tree().graph();
    let file = node(&graph.nodes, "file:logo.png");
    assert_eq!(file.parent.as_deref(), Some("dir:"));
    assert_eq!(file.metrics.keys().collect::<Vec<_>>(), ["bytes"]);
    assert_eq!(file.traits.get("kind"), Some(&json!("binary")));
    assert_eq!(file.traits.get("format"), Some(&json!("image/png")));
    assert_eq!(file.traits.get("language"), None);
}

#[test]
fn a_name_holding_a_hash_never_mints_an_id_the_core_reserves() {
    let graph = tree().graph();
    let file = graph.nodes.iter().find(|n| n.name == "odd#units").unwrap();
    assert_eq!(file.id, "file:a/odd%23units");
    assert!(kernel::validate(&graph, &crate::view::of()).is_ok());
}

#[test]
fn the_graph_has_no_edges_and_declares_its_intrinsics() {
    let graph = tree().graph();
    assert_eq!(graph.edges.len(), 0);
    assert_eq!(graph.domain.as_deref(), Some("filesystem"));
    assert_eq!(graph.intrinsics.unwrap().name, "filesystem");
    assert_eq!(graph.nodes.len(), 4 + 3);
}

#[test]
fn the_root_alone_declares_how_tokens_were_counted() {
    let graph = tree().graph();
    assert_eq!(node(&graph.nodes, "dir:").props, Some(json!({ "tokens": "o200k" })));
    assert_eq!(node(&graph.nodes, "dir:a").props, None);
}
