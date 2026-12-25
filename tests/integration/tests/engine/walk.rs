//! The engine's walk: every directory, in depth-first order whatever the threads; ignore files only when the domain
//! asks; raw bytes to the parse; text kept only when the domain reads text.

#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    reason = "a failed write is the test failing"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use engine::{Domain, Emit, Harvest, Reading, Source, Want};
use kernel::model::annotation::Annotations;
use kernel::model::graph::{Graph, Node};
use kernel::model::view::View;
use serde_json::json;

/// What the walk and the read hand a domain, written back as nodes: `d:<dir>` per directory, `f:<path>` per file with
/// what the parse saw (`seen` bytes, `first` byte) and what the source kept (`size`, `text` length).
struct Probe {
    ignores: bool,
    reads: Reading,
}

impl Domain for Probe {
    type Facts = (usize, Option<u8>);

    fn enters(&self, _dir: &str) -> bool {
        true
    }

    fn wants(&self, path: &str) -> Want {
        if Path::new(path).extension().is_some_and(|e| e == "md") {
            Want::Note
        } else {
            Want::Parse
        }
    }

    fn ignores(&self) -> bool {
        self.ignores
    }

    fn reads(&self) -> Reading {
        self.reads
    }

    fn parse(&self, _source: &Source, bytes: &[u8]) -> Self::Facts {
        (bytes.len(), bytes.first().copied())
    }

    fn emit(&self, harvest: Harvest<Self::Facts>) -> Emit {
        let node = |id: String, metrics: BTreeMap<String, f64>| Node {
            id,
            label: "N".into(),
            name: String::new(),
            parent: None,
            metrics,
            props: None,
            source: None,
            traits: BTreeMap::new(),
        };
        let dirs = harvest.dirs.iter().map(|dir| node(format!("d:{dir}"), BTreeMap::new()));
        let files = harvest.parsed.iter().map(|(source, (seen, first))| {
            let metrics = [
                ("seen", *seen as f64),
                ("first", first.map_or(-1.0, f64::from)),
                ("size", source.size as f64),
                ("text", source.text.len() as f64),
            ];
            node(
                format!("f:{}", source.path),
                metrics.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
            )
        });
        let notes = harvest
            .notes
            .iter()
            .map(|source| node(format!("n:{}", source.path), BTreeMap::new()));
        let graph = Graph {
            schema: "graph/0.1".into(),
            domain: None,
            title: Some(harvest.title),
            nodes: dirs.chain(files).chain(notes).collect(),
            edges: vec![],
            signals: vec![],
            intrinsics: None,
            namespaces: vec![],
            annotations: Annotations::default(),
            annotation_errors: vec![],
        };
        let view: View = serde_json::from_value(json!({
            "schema": "view/0.1", "roles": { "N": "unit" }, "strategy": { "type": "containment" }
        }))
        .unwrap();
        Emit { graph, view }
    }
}

const TEXT: Probe = Probe {
    ignores: false,
    reads: Reading::Text,
};

fn tree(name: &str, files: &[(&str, &[u8])], dirs: &[&str]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("engine-walk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    for dir in dirs {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for (path, bytes) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }
    root
}

fn scan(domain: &Probe, root: &Path) -> Vec<Node> {
    engine::run(domain, root).unwrap().graph.nodes
}

fn ids(nodes: &[Node]) -> Vec<&str> {
    nodes.iter().map(|n| n.id.as_str()).collect()
}

fn metric(nodes: &[Node], id: &str, key: &str) -> f64 {
    nodes.iter().find(|n| n.id == id).unwrap().metrics[key]
}

#[test]
fn every_directory_is_harvested_root_first_in_depth_first_order_and_an_empty_one_too() {
    let root = tree(
        "dirs",
        &[("a/x.txt", b"x"), ("a-b.txt", b"y"), ("a/b/z.txt", b"z")],
        &["e"],
    );
    let nodes = scan(&TEXT, &root);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        ids(&nodes),
        ["d:", "d:a", "d:a/b", "d:e", "f:a-b.txt", "f:a/b/z.txt", "f:a/x.txt"]
    );
}

#[test]
fn hidden_entries_are_walked() {
    let root = tree("hidden", &[(".env", b"k=v"), (".config/c.txt", b"c")], &[]);
    let nodes = scan(&TEXT, &root);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(ids(&nodes), ["d:", "d:.config", "f:.config/c.txt", "f:.env"]);
}

#[test]
fn ignore_files_leave_paths_out_only_when_the_domain_asks() {
    let files: &[(&str, &[u8])] = &[
        (".gitignore", b"skip.txt\nout/\n"),
        ("keep.txt", b"k"),
        ("skip.txt", b"s"),
        ("out/o.txt", b"o"),
        ("a/.ignore", b"deep.txt\n"),
        ("a/deep.txt", b"d"),
    ];
    let root = tree("ignores", files, &[]);
    let honoured = scan(
        &Probe {
            ignores: true,
            reads: Reading::Text,
        },
        &root,
    );
    let blind = scan(&TEXT, &root);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        ids(&honoured),
        ["d:", "d:a", "f:.gitignore", "f:a/.ignore", "f:keep.txt"]
    );
    assert!(ids(&blind).contains(&"f:skip.txt") && ids(&blind).contains(&"f:a/deep.txt"));
    assert!(ids(&blind).contains(&"d:out"));
}

#[test]
fn a_walk_on_many_threads_harvests_what_one_thread_does() {
    let files: Vec<(String, Vec<u8>)> = (0..300)
        .map(|i| {
            (
                format!("d{}/s{}/f{i}.{}", i % 7, i % 5, ["txt", "md"][i % 2]),
                vec![b'a'; i],
            )
        })
        .collect();
    let borrowed: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let root = tree("threads", &borrowed, &[]);
    let on = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| scan(&TEXT, &root))
    };
    let (one, many) = (on(1), on(8));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(one.len(), 1 + 7 + 7 * 5 + 300);
    assert_eq!(one, many);
}

#[test]
fn the_parse_sees_the_raw_bytes_and_the_source_keeps_text_only_when_read_as_text() {
    let png: &[u8] = &[0x89, b'P', b'N', b'G', 0, 0xff];
    let root = tree("bytes", &[("logo.png", png)], &[]);
    let text = scan(&TEXT, &root);
    let bytes = scan(
        &Probe {
            ignores: false,
            reads: Reading::Bytes,
        },
        &root,
    );
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(metric(&text, "f:logo.png", "first"), 137.0);
    assert_eq!(metric(&text, "f:logo.png", "seen"), 6.0);
    assert_eq!(metric(&bytes, "f:logo.png", "size"), 6.0);
    assert!(metric(&text, "f:logo.png", "text") > 0.0);
    assert_eq!(metric(&bytes, "f:logo.png", "text"), 0.0);
}

#[test]
#[cfg(unix)]
fn a_symlink_loop_is_not_followed() {
    let root = tree("loop", &[("a/x.txt", b"x")], &[]);
    std::os::unix::fs::symlink(&root, root.join("a/back")).unwrap();
    let nodes = scan(&TEXT, &root);
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(ids(&nodes), ["d:", "d:a", "f:a/x.txt"]);
}

#[test]
fn a_file_as_root_is_a_tree_of_that_one_file_titled_by_its_name() {
    let root = tree(
        "file",
        &[("keep.txt", b"kk"), ("other.txt", b"o"), ("n.md", b"n")],
        &["sub"],
    );
    let emit = engine::run(&TEXT, &root.join("keep.txt")).unwrap();
    let note = scan(&TEXT, &root.join("n.md"));
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(emit.graph.title.as_deref(), Some("keep.txt"));
    assert_eq!(ids(&emit.graph.nodes), ["d:", "f:keep.txt"]);
    assert!((metric(&emit.graph.nodes, "f:keep.txt", "seen") - 2.0).abs() < f64::EPSILON);
    assert_eq!(ids(&note), ["d:", "n:n.md"]);
}

#[test]
fn a_file_as_root_is_read_even_when_an_ignore_file_beside_it_excludes_it() {
    let root = tree("named", &[(".gitignore", b"keep.txt\n"), ("keep.txt", b"k")], &[]);
    let named = scan(
        &Probe {
            ignores: true,
            reads: Reading::Text,
        },
        &root.join("keep.txt"),
    );
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(ids(&named), ["d:", "f:keep.txt"]);
}

#[test]
fn a_missing_root_is_an_error_naming_it() {
    let missing = std::env::temp_dir().join(format!("engine-walk-missing-{}", std::process::id()));
    let error = engine::run(&TEXT, &missing).err().unwrap();
    assert_eq!(error.path, missing);
}
