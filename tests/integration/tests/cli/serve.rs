//! `egraph serve`: the lazy door, driven over real HTTP against a live process.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers: a failed spawn, read or parse is the test failing"
)]

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};

use crate::support::bin::egraph as bin;

fn contracts(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/resources/contracts")
        .join(name)
}

/// A live `egraph serve` on an ephemeral port, killed by its own handle when dropped.
struct Door {
    child: Child,
    address: String,
}

impl Door {
    fn open() -> Self {
        Self::over(&contracts("annotated/graph.json"), &contracts("view.json"), &[])
    }

    /// A door over a graph and its view, with `extra` arguments after them.
    fn over(graph: &Path, view: &Path, extra: &[&OsStr]) -> Self {
        let mut child = Command::new(bin())
            .args(["serve", "--port", "0", "--graph"])
            .arg(graph)
            .arg("--view")
            .arg(view)
            .args(extra)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().strip_prefix("listening http://").expect(&line).to_owned();
        Self { child, address }
    }

    /// Status, headers and body of a GET.
    fn get(&self, target: &str) -> (u16, String, String) {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        write!(
            stream,
            "GET {target} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            self.address
        )
        .unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_ascii_lowercase(), body.to_owned())
    }

    fn json(&self, target: &str) -> (u16, Value) {
        let (status, _, body) = self.get(target);
        (status, serde_json::from_str(&body).unwrap())
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

#[test]
fn the_projection_is_the_one_project_writes() {
    let door = Door::open();
    let out = std::env::temp_dir().join(format!("egraph-serve-{}.json", std::process::id()));
    let status = Command::new(bin())
        .arg("project")
        .arg("--graph")
        .arg(contracts("annotated/graph.json"))
        .arg("--view")
        .arg(contracts("view.json"))
        .arg("--out")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let (code, head, body) = door.get("/projection");
    assert_eq!(code, 200);
    assert!(head.contains("content-type: application/json"), "{head}");
    assert_eq!(body, std::fs::read_to_string(&out).unwrap());
    std::fs::remove_file(out).unwrap();
}

#[test]
fn the_projection_draws_the_strategy_asked_over_the_views() {
    let door = Door::over(
        &contracts("graph.json"),
        &contracts("view.json"),
        &[OsStr::new("--strategy"), OsStr::new(r#"{"type":"containment"}"#)],
    );
    let (code, projection) = door.json("/projection");
    assert_eq!((code, &projection["strategy"]), (200, &json!("containment")));
}

#[test]
fn the_projection_leaves_out_what_the_view_does_not_preload() {
    let (_, projection) = Door::open().json("/projection");
    assert!(projection.get("annotations").is_none());
    assert!(
        projection["units"]
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u.get("annotations").is_none())
    );
}

#[test]
fn a_node_answers_its_own_layers() {
    let (code, slice) = Door::open().json("/annotations?node=fn-getUser");
    assert_eq!(code, 200);
    assert_eq!(
        slice,
        json!({ "node": "fn-getUser", "layers": { "fn-getUser": { "acme.risk": { "findings": 0, "flagged": false, "score": 3 } } } })
    );
}

#[test]
fn a_subtree_answers_every_annotated_node_below_and_the_rollup() {
    let (code, slice) = Door::open().json("/annotations?node=m-core&depth=subtree");
    assert_eq!(code, 200);
    let layers = slice["layers"].as_object().unwrap();
    assert_eq!(layers.keys().collect::<Vec<_>>(), ["f-db", "fn-connect", "m-core"]);
    assert!(slice["rollups"]["m-core"]["acme.risk"].is_object(), "{slice}");
}

#[test]
fn a_namespace_filter_keeps_only_the_named_layers() {
    let (_, slice) = Door::open().json("/annotations?node=m-core&depth=subtree&ns=acme.tags");
    let names: Vec<_> = slice["layers"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|layers| layers.as_object().unwrap().keys().cloned())
        .collect();
    assert!(names.iter().all(|n| n == "acme.tags"), "{slice}");
    assert!(slice["rollups"]["m-core"].get("acme.risk").is_none(), "{slice}");
}

#[test]
fn an_unknown_node_is_a_404_with_its_code() {
    let (code, error) = Door::open().json("/annotations?node=ghost");
    assert_eq!(code, 404);
    assert_eq!(error["code"], "unknown-node");
}

#[test]
fn a_subtree_answers_what_it_weighs() {
    let door = Door::open();
    let (code, load) = door.json("/load?node=m-core&depth=subtree");
    assert_eq!(code, 200);
    let levels: Vec<u64> = load["levels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_u64().unwrap())
        .collect();
    assert_eq!(load["nodes"].as_u64().unwrap(), levels.iter().sum::<u64>(), "{load}");
    assert!(load["bytes"].is_u64(), "{load}");
    let (_, alone) = door.json("/load?node=m-core");
    assert_eq!(alone["nodes"], 1, "{alone}");
    assert_eq!(alone["levels"], json!([1]), "{alone}");
}

#[test]
fn a_slice_answers_its_nodes_and_the_edges_between_them() {
    let door = Door::open();
    let (code, slice) = door.json("/slice?node=m-core&depth=subtree");
    assert_eq!(code, 200);
    let ids: Vec<_> = slice["nodes"].as_array().unwrap().iter().map(|n| &n["id"]).collect();
    assert_eq!(ids, ["m-core", "f-db", "fn-connect"], "{slice}");
    assert_eq!(slice["nodes"][1]["parent"], "m-core");
    assert_eq!(slice["edges"], json!([]));
    let (_, alone) = door.json("/slice?node=f-user");
    assert_eq!(alone["nodes"].as_array().unwrap().len(), 1, "{alone}");
    let (code, error) = door.json("/slice?node=ghost");
    assert_eq!((code, &error["code"]), (404, &json!("unknown-node")));
}

#[test]
fn an_unknown_node_is_a_404_on_the_load_door_too() {
    let (code, error) = Door::open().json("/load?node=ghost");
    assert_eq!(code, 404);
    assert_eq!(error["code"], "unknown-node");
}

#[test]
fn an_undeclared_namespace_is_a_400_with_its_code() {
    let (code, error) = Door::open().json("/annotations?node=m-core&ns=ghost");
    assert_eq!(code, 400);
    assert_eq!(error["code"], "undeclared-namespace");
}

#[test]
fn a_depth_it_does_not_know_is_a_400() {
    let (code, _, _) = Door::open().get("/annotations?node=m-core&depth=deep");
    assert_eq!(code, 400);
}

#[test]
fn every_answer_may_be_read_from_another_origin() {
    let door = Door::open();
    let heads: Vec<_> = ["/projection", "/annotations?node=m-core", "/annotations?node=ghost"]
        .iter()
        .map(|target| door.get(target).1)
        .collect();
    assert!(
        heads.iter().all(|head| head.contains("access-control-allow-origin: *")),
        "{heads:?}"
    );
}

/// A source tree on disk, scanned by `egraph scan`, removed when dropped.
struct Tree {
    root: PathBuf,
    out: PathBuf,
}

impl Tree {
    const MAIN: &'static str = "def one():\n    return 1\n\n\ndef two():\n    return 2\n";

    fn scanned(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!("content-{name}-{}", std::process::id()));
        let (root, out) = (base.join("tree"), base.join("out"));
        fs::create_dir_all(root.join("pkg")).unwrap();
        fs::write(root.join("pkg/main.py"), Self::MAIN).unwrap();
        fs::write(root.join("pkg/other.py"), "def three():\n    pass\n").unwrap();
        let status = Command::new(bin())
            .arg("scan")
            .arg(&root)
            .arg("--out")
            .arg(&out)
            .stderr(Stdio::inherit())
            .status()
            .unwrap();
        assert!(status.success());
        Self { root, out }
    }

    fn door(&self, root: bool) -> Door {
        let root_args: [&OsStr; 2] = ["--root".as_ref(), self.root.as_os_str()];
        Door::over(
            &self.out.join("graph.json"),
            &self.out.join("view.json"),
            if root { &root_args } else { &[] },
        )
    }

    /// The node ids of a label, from the graph the scan wrote.
    fn ids(&self, label: &str) -> Vec<(String, Value)> {
        let graph: Value = serde_json::from_str(&fs::read_to_string(self.out.join("graph.json")).unwrap()).unwrap();
        graph["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["label"] == label)
            .map(|n| (n["id"].as_str().unwrap().to_owned(), n["source"].clone()))
            .collect()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(self.root.parent().unwrap()).ok();
    }
}

#[test]
fn a_function_answers_the_bytes_its_range_names() {
    let tree = Tree::scanned("function");
    let door = tree.door(true);
    let (id, source) = tree
        .ids("Function")
        .into_iter()
        .find(|(_, s)| s["range"]["line"] == 5)
        .unwrap();
    let (code, answer) = door.json(&format!("/content?node={id}"));
    assert_eq!(code, 200);
    let (start, end) = (
        source["range"]["start"].as_u64().unwrap(),
        source["range"]["end"].as_u64().unwrap(),
    );
    let bytes = fs::read(tree.root.join("pkg/main.py")).unwrap();
    let want = std::str::from_utf8(&bytes[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()]).unwrap();
    assert_eq!(want, "def two():\n    return 2");
    assert_eq!(
        answer,
        json!({ "node": id, "content": { id.clone(): { "uri": "pkg/main.py", "start": start, "end": end, "text": want } } })
    );
}

#[test]
fn a_subtree_answers_the_file_and_each_function_in_it_and_no_module() {
    let tree = Tree::scanned("subtree");
    let door = tree.door(true);
    let (code, answer) = door.json("/content?node=file:pkg/main.py&depth=subtree");
    assert_eq!(code, 200);
    let content = answer["content"].as_object().unwrap();
    assert_eq!(content.len(), 3, "{answer}");
    assert_eq!(content["file:pkg/main.py"]["text"], Tree::MAIN);
    let (code, answer) = door.json(&format!("/content?node={}", tree.ids("Module")[0].0));
    assert_eq!(
        (code, &answer["content"]),
        (200, &json!({})),
        "a node with no locator is absent"
    );
}

#[test]
fn a_file_edited_after_the_scan_answers_stale() {
    let tree = Tree::scanned("stale");
    let door = tree.door(true);
    fs::write(tree.root.join("pkg/main.py"), format!("# new\n{}", Tree::MAIN)).unwrap();
    let (_, answer) = door.json("/content?node=file:pkg/main.py&depth=subtree");
    let states: Vec<_> = answer["content"]
        .as_object()
        .unwrap()
        .values()
        .map(|c| c["state"].clone())
        .collect();
    assert_eq!(states, ["stale", "stale", "stale"], "{answer}");
    fs::remove_file(tree.root.join("pkg/main.py")).unwrap();
    let (_, answer) = door.json("/content?node=file:pkg/main.py");
    assert_eq!(
        answer["content"]["file:pkg/main.py"],
        json!({ "uri": "pkg/main.py", "state": "missing" })
    );
}

#[test]
fn an_unknown_node_is_a_404_with_its_code_on_the_content_door_too() {
    let tree = Tree::scanned("unknown");
    let (code, error) = tree.door(true).json("/content?node=ghost");
    assert_eq!((code, &error["code"]), (404, &json!("unknown-node")));
}

#[test]
fn a_door_without_a_root_has_no_content_to_give() {
    let tree = Tree::scanned("noroot");
    let (code, error) = tree.door(false).json("/content?node=file:pkg/main.py");
    assert_eq!((code, &error["code"]), (404, &json!("no-root")));
}

#[test]
fn a_content_depth_it_does_not_know_is_a_400_and_the_answer_is_readable_cross_origin() {
    let tree = Tree::scanned("depth");
    let door = tree.door(true);
    assert_eq!(door.get("/content?node=file:pkg/main.py&depth=deep").0, 400);
    assert!(
        door.get("/content?node=file:pkg/main.py")
            .1
            .contains("access-control-allow-origin: *")
    );
}
