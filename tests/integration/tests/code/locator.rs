//! The locator: every file and function node says where its literal text lies, in bytes of the file on disk.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use code::engine::Code;
use engine::annotator::{
    API_VERSION, Annotator, Cascade, Content, Failure, Input, Manifest, Mode, Patch, Put, Registry, Scope,
};
use kernel::hash::sha256 as digest;
use kernel::model::annotation::Namespace;
use kernel::model::graph::{Graph, Node};
use serde_json::{Value, json};

/// One function per language, each preceded by something multi-byte so a char column is not a byte offset.
const FILES: [(&str, &[u8], &str); 7] = [
    (
        "a.py",
        "# ñ\ndef f(a):\n    return a\n".as_bytes(),
        "def f(a):\n    return a",
    ),
    (
        "b.js",
        "// ñ\nfunction g() { return 1 }\n".as_bytes(),
        "function g() { return 1 }",
    ),
    (
        "c.rs",
        "// ñ\npub fn h() -> u8 { 1 }\n".as_bytes(),
        "pub fn h() -> u8 { 1 }",
    ),
    (
        "D.java",
        "// ñ\nclass D {\n    void m() { }\n}\n".as_bytes(),
        "void m() { }",
    ),
    ("e.go", "// ñ\nfunc k() {}\n".as_bytes(), "func k() {}"),
    (
        "f.c",
        "// ñ\nint n(void) { return 0; }\n".as_bytes(),
        "int n(void) { return 0; }",
    ),
    (
        "g.cpp",
        "// ñ\nint p() { return 1; }\n".as_bytes(),
        "int p() { return 1; }",
    ),
];

fn scan(name: &str, files: &[(&str, &[u8])]) -> Graph {
    scan_with(name, files, &Registry::new())
}

fn scan_with(name: &str, files: &[(&str, &[u8])], registry: &Registry) -> Graph {
    let root: PathBuf = std::env::temp_dir().join(format!("egraph-locator-{name}-{}", std::process::id()));
    for (path, bytes) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }
    let emit = engine::run_with(&Code::of(&[]), &root, registry).unwrap();
    fs::remove_dir_all(&root).unwrap();
    emit.graph
}

fn locator(node: &Node) -> &Value {
    node.source.as_ref().unwrap()
}

#[test]
fn a_function_range_slices_its_text_out_of_the_file_in_every_language() {
    let files = FILES.iter().map(|(p, b, _)| (*p, *b)).collect::<Vec<_>>();
    let graph = scan("slices", &files);
    for (path, bytes, expected) in FILES {
        let function = graph
            .nodes
            .iter()
            .find(|n| n.label == "Function" && n.parent.as_deref() == Some(&format!("file:{path}")))
            .unwrap_or_else(|| panic!("{path}: no function"));
        let range = &locator(function)["range"];
        let at = |key: &str| usize::try_from(range[key].as_u64().unwrap()).unwrap();
        let (start, end) = (at("start"), at("end"));
        assert_eq!(std::str::from_utf8(&bytes[start..end]).unwrap(), expected, "{path}");
        assert!(range["line"].as_u64().unwrap() >= 1, "{path}: the line stays");
    }
}

#[test]
fn a_file_carries_the_sha256_of_its_bytes_and_its_functions_find_it_by_uri() {
    let files = FILES.iter().map(|(p, b, _)| (*p, *b)).collect::<Vec<_>>();
    let graph = scan("hashes", &files);
    for (path, bytes, _) in FILES {
        let file = graph.nodes.iter().find(|n| n.id == format!("file:{path}")).unwrap();
        assert_eq!(locator(file)["hash"], digest(bytes).as_str(), "{path}: file");
        assert_eq!(locator(file)["uri"], path);
        assert!(
            locator(file).get("range").is_none(),
            "a file has no range: it is the whole"
        );
        let function = graph
            .nodes
            .iter()
            .find(|n| n.label == "Function" && n.parent.as_deref() == Some(&format!("file:{path}")))
            .unwrap();
        assert_eq!(locator(function)["uri"], path);
        assert!(
            locator(function).get("hash").is_none(),
            "{path}: one digest per file, on the file"
        );
    }
}

#[test]
fn a_file_that_is_not_utf8_keeps_its_hash_and_its_functions_get_no_range() {
    let bytes: &[u8] = b"def f():\n    return '\xff'\n";
    let graph = scan("lossy", &[("x.py", bytes)]);
    let file = graph.nodes.iter().find(|n| n.label == "File").unwrap();
    assert_eq!(locator(file)["hash"], digest(bytes).as_str());
    let function = graph.nodes.iter().find(|n| n.label == "Function").unwrap();
    let source = locator(function);
    assert!(
        source["range"].get("start").is_none(),
        "offsets of the lossy text would lie"
    );
    assert!(source["range"]["line"].is_u64());
}

#[test]
fn a_file_read_lossily_says_so_on_its_node_and_a_clean_one_says_nothing() {
    let graph = scan(
        "lossy-prop",
        &[("bad.py", b"x = '\xff'\n"), ("good.py", "x = 'é'\n".as_bytes())],
    );
    let props = |path: &str| {
        graph
            .nodes
            .iter()
            .find(|n| n.label == "File" && n.name == path)
            .unwrap()
            .props
            .clone()
    };
    assert_eq!(props("bad.py").unwrap()["lossy"], true);
    assert!(props("good.py").is_none());
}

#[test]
fn every_function_of_a_file_slices_to_its_own_text_nested_and_crlf_alike() {
    let python =
        "class A:\n    def m(self):\n        def inner(): pass\n        return inner\n\n@d\nasync def f(): pass\n";
    let rust =
        "struct S;\r\nimpl S {\r\n    pub(crate) fn é(&self) {\r\n        let _ = 'ñ';\r\n    }\r\n}\r\nfn z() {}";
    let graph = scan("nested", &[("m.py", python.as_bytes()), ("r.rs", rust.as_bytes())]);
    let slices = |path: &str, text: &str| {
        graph
            .nodes
            .iter()
            .filter(|n| n.label == "Function" && n.parent.as_deref() == Some(&format!("file:{path}")))
            .map(|n| {
                let range = &locator(n)["range"];
                let at = |key: &str| usize::try_from(range[key].as_u64().unwrap()).unwrap();
                text[at("start")..at("end")].to_owned()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        slices("m.py", python),
        [
            "def m(self):\n        def inner(): pass\n        return inner",
            "def inner(): pass",
            "@d\nasync def f(): pass"
        ]
    );
    assert_eq!(
        slices("r.rs", rust),
        ["pub(crate) fn é(&self) {\r\n        let _ = 'ñ';\r\n    }", "fn z() {}"]
    );
}

/// A node annotator that asks for content and writes it back, or `false` when none was handed.
struct Reader(Manifest);

impl Annotator for Reader {
    fn manifest(&self) -> &Manifest {
        &self.0
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        let Input::Node { node, content, .. } = input else {
            return Err(Failure::error("not a node"));
        };
        Ok(vec![Put {
            target: node.id.clone(),
            key: "text".into(),
            value: content.map_or(json!(false), |t| json!(t)),
        }])
    }
}

fn reading() -> Registry {
    let mut registry = Registry::new();
    registry
        .add(Arc::new(Reader(Manifest {
            namespace: Namespace {
                name: "probe.text".into(),
                version: "1".into(),
                provenance: "probe:text@1".into(),
                rollup: BTreeMap::new(),
                schema: None,
            },
            scope: Scope::Node,
            mode: Mode::Direct,
            stage: 0,
            reads: vec![],
            languages: vec![],
            content: Content::Node,
            cascade: Cascade::None,
            api_version: API_VERSION,
        })))
        .unwrap();
    registry
}

#[test]
fn an_annotator_asking_for_content_gets_each_function_and_file_text_in_every_language() {
    let files = FILES.iter().map(|(p, b, _)| (*p, *b)).collect::<Vec<_>>();
    let graph = scan_with("content", &files, &reading());
    let text = |id: &str| graph.annotations.nodes[id]["probe.text"]["text"].clone();
    for (path, bytes, expected) in FILES {
        let function = graph
            .nodes
            .iter()
            .find(|n| n.label == "Function" && n.parent.as_deref() == Some(&format!("file:{path}")))
            .unwrap();
        assert_eq!(text(&function.id), json!(expected), "{path}: function");
        assert_eq!(
            text(&format!("file:{path}")),
            json!(std::str::from_utf8(bytes).unwrap()),
            "{path}: file"
        );
    }
}

#[test]
fn a_function_of_a_file_that_is_not_utf8_gets_no_content() {
    let graph = scan_with(
        "content-lossy",
        &[("x.py", b"def f():\n    return '\xff'\n")],
        &reading(),
    );
    let function = graph.nodes.iter().find(|n| n.label == "Function").unwrap();
    assert_eq!(
        graph.annotations.nodes[&function.id]["probe.text"]["text"],
        json!(false)
    );
}
