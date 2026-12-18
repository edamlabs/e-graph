//! `compat.toml` of the naming crate: its own version and the one core contract it reads, no engines.

#![allow(clippy::unwrap_used, reason = "a missing key or file is the gate failing")]

use std::fs;
use std::path::Path;

use egraph_core::model::graph;
use toml::Table;

fn manifest() -> Table {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("compat.toml"))
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn compat_version_is_the_crates() {
    assert_eq!(manifest()["version"].as_str().unwrap(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn compat_contract_is_what_the_core_emits() {
    assert_eq!(manifest()["contract"]["consumes"].as_str().unwrap(), graph::SCHEMA);
}

#[test]
fn compat_has_no_engine() {
    assert!(!manifest().contains_key("engine"));
}
