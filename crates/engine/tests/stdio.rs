//! The out-of-process binding: Python probes over stdio, standard library only, no Rust to plug in.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed spawn or lookup is the test failing"
)]

use std::path::Path;
use std::sync::Arc;

use egraph_core::model::annotation::ErrorKind;
use egraph_engine::annotator::{Annotator, Registry};
use egraph_engine::config::Config;
use egraph_engine::stdio::{Spec, StdioAnnotator};
use serde_json::json;
use toy::scan;

#[path = "support/toy.rs"]
mod toy;

fn probe(file: &str) -> String {
    format!("{}/../../tests/resources/annotators/{file}", env!("CARGO_MANIFEST_DIR"))
}

fn config(entries: &[(&str, Option<u64>)]) -> Config {
    let text = entries
        .iter()
        .map(|(file, timeout)| {
            format!(
                "[[annotator]]\ncommand = [\"python3\", \"{}\"]\n{}\n",
                probe(file),
                timeout.map_or_else(String::new, |t| format!("timeout_ms = {t}"))
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Config::parse(&text).unwrap()
}

fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[test]
fn a_python_probe_plugs_in_and_is_asked_in_batches() {
    let loaded = config(&[("chars.py", None)]).registry();
    let graph = scan("stdio", &loaded.registry);
    let layer = |id: &str| graph.annotations.nodes[id]["probe.chars"].clone();
    assert_eq!(layer("file:a.txt")["chars"], json!(5));
    assert_eq!(layer("root")["batch"], json!(4), "the four nodes went in one message");
    assert_eq!(graph.annotation_errors, vec![]);
    assert_eq!(graph.namespaces[0].name, "probe.chars");
}

#[test]
fn a_crash_is_a_record_and_the_scan_completes_with_nothing_left_running() {
    let spec = config(&[("crash.py", None)]).annotators.remove(0);
    let crashing = Arc::new(StdioAnnotator::spawn(&spec).unwrap());
    let pid = crashing.pid();
    let mut registry = Registry::new();
    registry.add(Arc::clone(&crashing) as Arc<dyn Annotator>).unwrap();
    let graph = scan("crash", &registry);
    assert_eq!(graph.annotation_errors.len(), 1);
    assert_eq!(graph.annotation_errors[0].kind, ErrorKind::Error);
    assert!(graph.annotation_errors[0].message.contains("exited"));
    assert!(graph.annotations.nodes.is_empty());
    drop(registry);
    drop(crashing);
    assert!(!alive(pid));
}

#[test]
fn a_hang_is_killed_at_its_timeout() {
    let spec = config(&[("hang.py", Some(300))]).annotators.remove(0);
    let hanging = Arc::new(StdioAnnotator::spawn(&spec).unwrap());
    let pid = hanging.pid();
    let mut registry = Registry::new();
    registry.add(Arc::clone(&hanging) as Arc<dyn Annotator>).unwrap();
    let graph = scan("hang", &registry);
    assert_eq!(graph.annotation_errors[0].kind, ErrorKind::Timeout);
    assert!(!alive(pid), "killed by its own pid before the scan ended");
}

#[test]
fn what_cannot_start_or_collides_is_a_record_beside_what_works() {
    let mut config = config(&[("chars.py", None), ("chars.py", None)]);
    config.annotators.push(Spec {
        command: vec!["/nonexistent/annotator".into()],
        mode: None,
        timeout_ms: None,
    });
    let loaded = config.registry();
    let graph = scan("refused", &loaded.registry);
    let kinds: Vec<ErrorKind> = graph.annotation_errors.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![ErrorKind::Error, ErrorKind::Refused]);
    assert!(graph.annotations.nodes["root"].contains_key("probe.chars"));
}

#[test]
fn the_order_of_the_file_changes_nothing() {
    let forward = scan(
        "order",
        &config(&[("chars.py", None), ("hang.py", Some(200))])
            .registry()
            .registry,
    );
    let reverse = scan(
        "order",
        &config(&[("hang.py", Some(200)), ("chars.py", None)])
            .registry()
            .registry,
    );
    assert_eq!(
        serde_json::to_string(&forward).unwrap(),
        serde_json::to_string(&reverse).unwrap()
    );
}
