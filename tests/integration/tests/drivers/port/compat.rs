//! `compat.toml` of the naming crate: its own version and the one core contract it reads, no engines.

#![allow(clippy::unwrap_used, reason = "a missing key or file is the gate failing")]

use std::fs;
use std::path::Path;

use kernel::model::graph;
use port::retrieve::{Hops, Shape};
use toml::Table;

fn manifest() -> Table {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/drivers/port/compat.toml"))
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

#[test]
fn compat_retrieval_is_the_questions_the_code_asks() {
    let manifest = manifest();
    let retrieval = manifest["retrieval"].as_table().unwrap();
    let kinds: Vec<&str> = retrieval["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap())
        .collect();
    assert_eq!(kinds, Shape::ALL.map(Shape::name));
    assert_eq!(retrieval["max_hops"].as_integer().unwrap(), i64::from(Hops::MAX));
}

#[test]
fn compat_driver_is_the_two_things_a_driver_is_for() {
    let manifest = manifest();
    let methods: Vec<&str> = manifest["interface"]["methods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect();
    assert_eq!(methods, ["ingest", "retrieve"]);
}
