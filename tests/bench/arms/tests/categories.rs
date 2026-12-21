//! One taxonomy on both sides: the categories of `kernel::algo::Category` are exactly the modules of the bench's
//! `src/algo/` and of the core's `algo/` (beside the graph itself and the tests).

#![allow(clippy::unwrap_used, reason = "a failed read is the test failing")]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use kernel::algo::Category;

/// The `.rs` stems directly under `dir`.
fn modules(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect()
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn categories() -> BTreeSet<String> {
    Category::ALL.iter().map(|c| c.name().to_owned()).collect()
}

#[test]
fn the_bench_has_one_module_per_category() {
    assert_eq!(modules(&root().join("tests/bench/arms/src/algo")), categories());
}

#[test]
fn the_core_has_one_module_per_category() {
    let mut core = modules(&root().join("crates/kernel/src/algo"));
    core.remove("digraph");
    core.remove("tests");
    assert_eq!(core, categories());
}
