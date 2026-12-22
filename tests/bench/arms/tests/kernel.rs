//! `kernel-arm` against a hand-made Graphalytics dataset: the output the contract asks for, and `unsupported`.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed read, write or spawn is the test failing"
)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Vertices 10 20 30 40 50 60; edges 10→20 20→30 30→20 40→30; 50 and 60 alone; BFS from 10.
fn dataset(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{name}.v")), "10\n20\n30\n40\n50\n60\n").unwrap();
    fs::write(dir.join(format!("{name}.e")), "10 20\n20 30\n30 20\n40 30\n").unwrap();
    fs::write(
        dir.join(format!("{name}.properties")),
        format!("graph.{name}.directed = true\ngraph.{name}.bfs.source-vertex = 10\n"),
    )
    .unwrap();
    dir
}

fn arm(name: &str, algorithm: &str) -> (String, serde_json::Value) {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{algorithm}-out"));
    let status = Command::new(env!("CARGO_BIN_EXE_kernel-arm"))
        .arg("--dataset")
        .arg(dataset(name))
        .args(["--algorithm", algorithm, "--out"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let result = serde_json::from_str(&fs::read_to_string(out.join("result.json")).unwrap()).unwrap();
    (fs::read_to_string(out.join("output.tsv")).unwrap_or_default(), result)
}

#[test]
fn bfs_prints_the_hops_and_the_unreached_as_graphalytics_does() {
    let (output, result) = arm("bfs-small", "bfs");
    assert_eq!(
        output,
        "10\t0\n20\t1\n30\t2\n40\t9223372036854775807\n50\t9223372036854775807\n60\t9223372036854775807\n"
    );
    assert_eq!(result["schema"], "bench/1");
    assert_eq!(result["output"], "output.tsv");
}

#[test]
fn scc_groups_the_cycle_and_leaves_the_rest_alone() {
    let (output, _) = arm("scc-small", "scc");
    let label = |vertex: &str| {
        output
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{vertex}\t")))
            .unwrap()
            .to_owned()
    };
    assert_eq!(label("20"), label("30"));
    let alone: std::collections::BTreeSet<String> = ["10", "20", "40", "50", "60"].map(label).into();
    assert_eq!(alone.len(), 5);
}

#[test]
fn layers_count_the_longest_chain_down_to_a_sink() {
    let (output, _) = arm("layers-small", "layers");
    assert_eq!(output, "10\t1\n20\t0\n30\t0\n40\t1\n50\t0\n60\t0\n");
}

/// The arm reads what `arms::graphalytics::Dataset` reads, not a reader of its own: a vertex line is its id first
/// (a further column is a value), and an undirected dataset runs both ways.
#[test]
fn the_arm_reads_the_dataset_the_way_the_harness_does() {
    let name = "shared-reader";
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{name}.v")), "10 a\n20 b\n30 c\n").unwrap();
    fs::write(dir.join(format!("{name}.e")), "10 20\n20 30\n").unwrap();
    fs::write(
        dir.join(format!("{name}.properties")),
        format!("graph.{name}.directed = false\ngraph.{name}.bfs.source-vertex = 30\n"),
    )
    .unwrap();
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-out"));
    let status = Command::new(env!("CARGO_BIN_EXE_kernel-arm"))
        .arg("--dataset")
        .arg(&dir)
        .args(["--algorithm", "bfs", "--out"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        fs::read_to_string(out.join("output.tsv")).unwrap(),
        "10\t2\n20\t1\n30\t0\n"
    );
}
