//! `compat.toml` is the one statement of what this driver targets; this gate keeps it equal to the code, the lockfile
//! and the live tests, with no Docker.

#![allow(clippy::unwrap_used, reason = "a missing key or file is the gate failing")]

use std::fs;
use std::path::{Path, PathBuf};

use cypher::bank::server;
use kernel::model::graph;
use port::retrieve::Shape;
use toml::{Table, Value};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/drivers/cypher")
}

fn manifest() -> Table {
    fs::read_to_string(root().join("compat.toml")).unwrap().parse().unwrap()
}

fn text<'a>(table: &'a Table, key: &str) -> &'a str {
    table.get(key).and_then(Value::as_str).unwrap()
}

fn engines(manifest: &Table) -> Vec<&Table> {
    manifest["engine"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_table().unwrap())
        .collect()
}

fn engine<'a>(manifest: &'a Table, name: &str) -> &'a Table {
    engines(manifest).into_iter().find(|e| text(e, "name") == name).unwrap()
}

fn locked(package: &str) -> String {
    let lock: Table = fs::read_to_string(root().join("../../../Cargo.lock"))
        .unwrap()
        .parse()
        .unwrap();
    lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"].as_str() == Some(package))
        .map(|p| text(p.as_table().unwrap(), "version").to_owned())
        .unwrap()
}

/// Every Rust file below `dir`.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| if path.is_dir() { rust_files(&path) } else { vec![path] })
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect()
}

/// The tests that name the engines: the unit tests inside the crate's modules and the integration tests of its door.
fn tests_source() -> String {
    let door = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drivers/cypher");
    rust_files(&root().join("src"))
        .into_iter()
        .filter(|path| path.ends_with("tests.rs"))
        .chain(
            rust_files(&door)
                .into_iter()
                .filter(|path| !path.ends_with("compat.rs")),
        )
        .map(|path| fs::read_to_string(path).unwrap())
        .collect()
}

#[test]
fn compat_version_is_the_crates() {
    assert_eq!(text(&manifest(), "version"), env!("CARGO_PKG_VERSION"));
}

#[test]
fn compat_states_no_algorithm() {
    assert!(
        engines(&manifest()).iter().all(|e| !e.contains_key("algorithms")),
        "the driver runs no algorithm: tests/bench/arms owns them"
    );
}

#[test]
fn compat_contract_is_what_the_core_emits() {
    assert_eq!(
        text(manifest()["contract"].as_table().unwrap(), "consumes"),
        graph::SCHEMA
    );
}

#[test]
fn compat_pins_are_the_banks() {
    let manifest = manifest();
    let pins = [
        ("neo4j", server::neo4j::IMAGE, server::neo4j::PINNED),
        ("memgraph", server::memgraph::IMAGE, server::memgraph::PINNED),
    ];
    for (name, image, pinned) in pins {
        let found = engine(&manifest, name);
        assert_eq!(text(found, "image"), image, "{name} image");
        assert_eq!(text(found, "server"), pinned, "{name} server prefix");
    }
    assert_eq!(text(engine(&manifest, "ladybug"), "server"), server::ladybug::PINNED);
}

#[test]
fn compat_images_are_the_ones_up_sh_starts() {
    let up = fs::read_to_string(root().join("../../../tests/integration/drivers/up.sh")).unwrap();
    for found in engines(&manifest()).into_iter().filter(|e| e.contains_key("image")) {
        assert!(
            up.contains(text(found, "image")),
            "{} image is not in up.sh",
            text(found, "name")
        );
    }
    let neo4j = manifest();
    assert!(up.contains(&format!("GDS_VERSION=\"{}\"", text(engine(&neo4j, "neo4j"), "gds"))));
}

#[test]
fn compat_ladybug_library_is_the_locked_crates() {
    let config: Table = fs::read_to_string(root().join("../../../.cargo/config.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        config["env"]["LBUG_VERSION"].as_str().unwrap(),
        locked("lbug"),
        "lbug downloads its prebuilt library from the latest release unless LBUG_VERSION pins it"
    );
}

#[test]
fn compat_clients_are_the_locked_ones() {
    for found in engines(&manifest()) {
        assert_eq!(
            text(found, "client_version"),
            locked(text(found, "client")),
            "{}",
            text(found, "name")
        );
    }
}

#[test]
fn compat_tested_range_stays_in_the_pin() {
    for found in engines(&manifest()) {
        let tested = found["tested"].as_array().unwrap();
        assert!(!tested.is_empty(), "{} has no tested version", text(found, "name"));
        assert!(
            tested
                .iter()
                .all(|v| v.as_str().is_some_and(|v| v.starts_with(text(found, "server")))),
            "{} tests outside its pin",
            text(found, "name")
        );
    }
}

#[test]
fn compat_tested_engines_have_a_test_named_after_them() {
    let source = tests_source();
    for found in engines(&manifest())
        .into_iter()
        .filter(|e| text(e, "status") == "tested")
    {
        let name = text(found, "name");
        assert!(
            source.contains(&format!("fn {name}_")),
            "`{name}` is tested but no test is named `{name}_...`"
        );
    }
}

#[test]
fn compat_retrieval_is_every_question_each_engine_answers() {
    let questions: Vec<&str> = Shape::ALL.iter().map(|shape| shape.name()).collect();
    for found in engines(&manifest()) {
        let name = text(found, "name");
        let words = |key: &str| -> Vec<&str> {
            found[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect()
        };
        assert_eq!(words("retrieval"), questions, "{name} answers every question");
        assert!(
            words("retrieval_client").iter().all(|asked| questions.contains(asked)),
            "{name} composes only questions it answers"
        );
        assert!(
            tests_source().contains(&format!("fn {name}_retrieval_matches_the_oracle")),
            "`{name}` has no test `{name}_retrieval_matches_the_oracle`"
        );
    }
}
