#![allow(clippy::unwrap_used, reason = "a failed temp write is the test failing")]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::adapters::cache::{CacheAdapter, Found};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ontology-cache-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.join("reason.json")
}

fn found() -> BTreeMap<String, Found> {
    BTreeMap::from([
        ("k1".to_owned(), Ok(vec!["http://x/A".to_owned()])),
        ("k2".to_owned(), Err("why".to_owned())),
    ])
}

#[test]
fn what_a_scan_keeps_the_next_one_reads() {
    let path = temp("round");
    CacheAdapter::open(Some(&path)).keep(&found());
    let read = CacheAdapter::open(Some(&path));
    assert_eq!(
        (read.get("k1"), read.get("k2"), read.get("k3")),
        (found().get("k1"), found().get("k2"), None)
    );
}

#[test]
fn a_cache_of_another_stamp_or_unreadable_is_empty() {
    let stale = temp("stale");
    fs::write(
        &stale,
        r#"{"stamp":"ontology@0.0.0 rustdl@0.1.0","closures":{"k1":{"unsatisfiable":[]}}}"#,
    )
    .unwrap();
    let broken = temp("broken");
    fs::write(&broken, b"{not json").unwrap();
    assert_eq!(CacheAdapter::open(Some(&stale)).get("k1"), None);
    assert_eq!(CacheAdapter::open(Some(&broken)).get("k1"), None);
    assert_eq!(
        CacheAdapter::open(Some(&temp("absent").with_file_name("none.json"))).get("k1"),
        None
    );
}

#[test]
fn a_closure_left_out_of_a_scan_leaves_the_cache() {
    let path = temp("prune");
    CacheAdapter::open(Some(&path)).keep(&found());
    CacheAdapter::open(Some(&path)).keep(&BTreeMap::from([("k2".to_owned(), Err("why".to_owned()))]));
    let read = CacheAdapter::open(Some(&path));
    assert_eq!((read.get("k1"), read.get("k2").is_some()), (None, true));
}

#[test]
fn a_key_depends_on_every_hash_and_its_order() {
    let key = |hashes: &[&str]| CacheAdapter::key(hashes.iter().copied());
    assert_eq!(key(&["a", "b"]), key(&["a", "b"]));
    assert_ne!(key(&["a", "b"]), key(&["b", "a"]));
    assert_ne!(key(&["a"]), key(&["a", "b"]));
}

#[test]
fn the_first_scan_into_a_directory_not_made_yet_keeps_its_cache() {
    let path = temp("fresh").with_file_name("not-yet").join("reason.json");
    let _ = fs::remove_dir_all(path.parent().unwrap());
    CacheAdapter::open(Some(&path)).keep(&found());
    assert!(CacheAdapter::open(Some(&path)).get("k1").is_some());
}
