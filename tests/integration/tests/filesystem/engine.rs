//! The filesystem domain through the engine: a written tree and a real one, read as directories and files whose facts
//! agree with the disk.

#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    reason = "a failed write is the test failing"
)]

use std::fs;
use std::path::{Path, PathBuf};

use filesystem::engine::Filesystem;
use filesystem::facts::Count;
use kernel::model::graph::{Graph, Node};
use serde_json::json;

const PNG: [u8; 16] = [
    0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 0, 0, 13, b'I', b'H', b'D', b'R',
];

fn tree(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("filesystem-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let files: [(&str, &[u8]); 5] = [
        ("src/main.rs", b"fn main() {\n    run();\n}\n"),
        ("logo.png", &PNG),
        ("build.log", b"noise\n"),
        (".gitignore", b"*.log\n"),
        (".hidden/secret", b"x"),
    ];
    fs::create_dir_all(root.join("empty")).unwrap();
    for (path, bytes) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }
    root
}

fn graph(domain: Filesystem, root: &Path) -> Graph {
    let emit = engine::run(&domain, root).unwrap();
    assert!(kernel::validate(&emit.graph, &emit.view).is_ok());
    emit.graph
}

fn node<'a>(graph: &'a Graph, id: &str) -> Option<&'a Node> {
    graph.nodes.iter().find(|n| n.id == id)
}

fn ids(graph: &Graph) -> Vec<&str> {
    graph.nodes.iter().map(|n| n.id.as_str()).collect()
}

#[test]
fn a_written_tree_reads_as_directories_and_files() {
    let root = tree("written");
    let graph = graph(Filesystem::default(), &root);
    assert_eq!(
        ids(&graph),
        [
            "dir:",
            "dir:empty",
            "dir:src",
            "file:build.log",
            "file:logo.png",
            "file:src/main.rs"
        ]
    );
    let main = node(&graph, "file:src/main.rs").unwrap();
    assert_eq!(main.metrics.get("bytes"), Some(&25.0));
    assert_eq!(main.metrics.get("lines"), Some(&3.0));
    assert_eq!(main.metrics.get("tokens"), Some(&9.0));
    assert_eq!(main.traits.get("language"), Some(&json!("Rust")));
    let logo = node(&graph, "file:logo.png").unwrap();
    assert_eq!(logo.metrics.keys().collect::<Vec<_>>(), ["bytes"]);
    assert_eq!(logo.traits.get("format"), Some(&json!("image/png")));
    assert_eq!(
        node(&graph, "dir:").unwrap().props,
        Some(json!({ "tokens": "estimate" }))
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn hidden_entries_and_ignored_files_come_in_only_when_asked() {
    let root = tree("asked");
    let ignoring = graph(Filesystem::default().with_ignores(true), &root);
    assert!(node(&ignoring, "file:build.log").is_none());
    let hidden = graph(Filesystem::default().with_hidden(true), &root);
    assert!(node(&hidden, "file:.hidden/secret").is_some());
    assert!(node(&hidden, "file:.gitignore").is_some());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_exact_count_tokenizes_and_says_so() {
    let root = tree("exact");
    let graph = graph(Filesystem::default().with_count(Count::O200k), &root);
    assert_eq!(node(&graph, "dir:").unwrap().props, Some(json!({ "tokens": "o200k" })));
    let main = node(&graph, "file:src/main.rs").unwrap();
    assert!(main.metrics["tokens"] > 0.0 && main.metrics["tokens"] < 25.0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_real_tree_agrees_with_the_disk_file_by_file() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/kernel");
    let graph = graph(Filesystem::default(), &root);
    let files: Vec<&Node> = graph.nodes.iter().filter(|n| n.label == "File").collect();
    assert!(files.len() > 50);
    let read: Vec<(&str, f64, Option<f64>)> = files
        .iter()
        .map(|file| {
            (
                file.id.as_str(),
                file.metrics["bytes"],
                file.metrics.get("lines").copied(),
            )
        })
        .collect();
    let disk: Vec<(&str, f64, Option<f64>)> = files
        .iter()
        .map(|file| {
            let bytes = fs::read(root.join(file.id.trim_start_matches("file:"))).unwrap();
            let text = !bytes[..bytes.len().min(8192)].contains(&0);
            let newlines = (bytes.split(|&b| b == b'\n').count() - 1) as f64;
            (file.id.as_str(), bytes.len() as f64, text.then_some(newlines))
        })
        .collect();
    assert_eq!(read, disk);
}
