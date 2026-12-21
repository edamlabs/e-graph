//! The arm end to end through its binary: a `bench/1` result and a sorted output, or `unsupported`.

#![allow(clippy::unwrap_used, reason = "a failed read is the test failing")]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn arm(algorithm: &str, out: &Path) {
    arm_in("flat", algorithm, out);
}

fn arm_in(mode: &str, algorithm: &str, out: &Path) {
    let status = Command::new(env!("CARGO_BIN_EXE_egraph-sparql-arm"))
        .args([
            "--engine",
            "oxigraph",
            "--algorithm",
            algorithm,
            "--threads",
            "1",
            "--mode",
            mode,
            "--scope",
            "bench",
        ])
        .arg("--dataset")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/resources/tiny"))
        .arg("--out")
        .arg(out)
        .status()
        .unwrap();
    assert!(status.success());
}

fn out(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

#[test]
fn arm_bfs_writes_result_and_sorted_output() {
    let dir = out("arm-bfs");
    arm("bfs", &dir);
    let result: Value = serde_json::from_str(&fs::read_to_string(dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(result["schema"], "bench/1");
    assert_eq!(
        (result["engine"].as_str(), result["algorithm"].as_str()),
        (Some("oxigraph"), Some("bfs"))
    );
    assert_eq!(result["output"], "output.tsv");
    assert!(result["load_ms"].is_u64() && result["project_ms"].is_u64() && result["algorithm_ms"].is_u64());
    assert!(result["rss_kb"].as_u64().unwrap() > 0);
    assert_eq!(
        fs::read_to_string(dir.join("output.tsv")).unwrap(),
        "1\t0\n2\t1\n3\t1\n4\t2\n5\t3\n6\t9223372036854775807\n7\t9223372036854775807\n"
    );
}

#[test]
fn arm_typed_walks_the_same_depths_as_flat() {
    let (flat, typed) = (out("arm-bfs-flat"), out("arm-bfs-typed"));
    arm_in("flat", "bfs", &flat);
    arm_in("typed", "bfs", &typed);
    assert_eq!(
        fs::read_to_string(typed.join("output.tsv")).unwrap(),
        fs::read_to_string(flat.join("output.tsv")).unwrap()
    );
}

#[test]
fn arm_without_a_sparql_form_writes_unsupported() {
    let dir = out("arm-scc");
    arm("scc", &dir);
    let result: Value = serde_json::from_str(&fs::read_to_string(dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(result["unsupported"], true);
    assert!(!dir.join("output.tsv").exists());
}
