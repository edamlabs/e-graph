//! `egraph serve`: the lazy door, driven over real HTTP against a live process.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers: a failed spawn, read or parse is the test failing"
)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_egraph");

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
        let mut child = Command::new(BIN)
            .args(["serve", "--port", "0", "--graph"])
            .arg(contracts("annotated/graph.json"))
            .arg("--view")
            .arg(contracts("view.json"))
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
    let status = Command::new(BIN)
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
