//! The binary end to end: validate and project the contract example, and fail as the contract says.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed read, write or spawn is the test failing"
)]

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn contracts(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/resources/contracts")
        .join(name)
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn egraph<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_egraph")).args(args).output().unwrap()
}

fn validate(graph: &Path) -> Output {
    egraph([
        OsStr::new("validate"),
        OsStr::new("--graph"),
        graph.as_os_str(),
        OsStr::new("--view"),
        contracts("view.json").as_os_str(),
    ])
}

fn project(cut: Option<&Path>, out: &Path) -> Output {
    let mut args: Vec<&OsStr> = vec![OsStr::new("project"), OsStr::new("--graph")];
    let (graph, view) = (contracts("graph.json"), contracts("view.json"));
    args.extend([graph.as_os_str(), OsStr::new("--view"), view.as_os_str()]);
    args.extend(cut.into_iter().flat_map(|c| [OsStr::new("--cut"), c.as_os_str()]));
    args.extend([OsStr::new("--out"), out.as_os_str()]);
    egraph(args)
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn committed_projection() -> String {
    fs::read_to_string(contracts("projection.json")).unwrap()
}

#[test]
fn validate_accepts_the_example() {
    let out = validate(&contracts("graph.json"));
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn project_writes_the_committed_projection() {
    let written = scratch("projection.json");
    let out = project(None, &written);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(&written).unwrap(), committed_projection());
}

#[test]
fn project_reads_the_cut_file() {
    let cut = scratch("cut-empty.json");
    fs::write(&cut, "{}").unwrap();
    let written = scratch("projection-cut.json");
    let out = project(Some(cut.as_path()), &written);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(&written).unwrap(), committed_projection());
}

#[test]
fn project_cut_naming_an_unknown_container_exits_one_with_its_code() {
    let cut = scratch("cut-unknown.json");
    fs::write(&cut, r#"{"collapsed":["nope"]}"#).unwrap();
    let out = project(Some(cut.as_path()), &scratch("never.json"));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).starts_with("unknown-cut-node: "), "{}", stderr(&out));
}

#[test]
fn validate_bad_schema_exits_one_with_code_and_message() {
    let bad = scratch("bad-graph.json");
    fs::write(&bad, r#"{"schema":"graph/9.9","nodes":[],"edges":[]}"#).unwrap();
    let out = validate(&bad);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).starts_with("unsupported-schema: "), "{}", stderr(&out));
}

#[test]
fn validate_unreadable_and_unparsable_files_exit_one() {
    let garbage = scratch("garbage.json");
    fs::write(&garbage, "not json").unwrap();
    for (graph, prefix) in [(scratch("missing.json"), "io: "), (garbage, "parse: ")] {
        let out = validate(&graph);
        assert_eq!(out.status.code(), Some(1));
        assert!(stderr(&out).starts_with(prefix), "{}", stderr(&out));
    }
}

#[test]
fn scan_writes_a_graph_and_a_view_the_binary_then_validates() {
    let root = scratch("scan-tree");
    fs::create_dir_all(root.join("pkg")).unwrap();
    fs::write(root.join("pkg/__init__.py"), "").unwrap();
    fs::write(
        root.join("pkg/a.py"),
        "from pkg import b\ndef f(x):\n    return x or 1\n",
    )
    .unwrap();
    fs::write(root.join("pkg/b.py"), "").unwrap();
    let out = scratch("scan-out");
    let scan = egraph([
        OsStr::new("scan"),
        root.as_os_str(),
        OsStr::new("--out"),
        out.as_os_str(),
    ]);
    assert!(scan.status.success(), "{}", String::from_utf8_lossy(&scan.stderr));
    let graph = fs::read_to_string(out.join("graph.json")).unwrap();
    assert!(
        graph.contains("\"file:pkg/b.py\"") && graph.contains("\"complexity\": 2.0"),
        "{graph}"
    );
    let check = egraph([
        OsStr::new("validate"),
        OsStr::new("--graph"),
        out.join("graph.json").as_os_str(),
        OsStr::new("--view"),
        out.join("view.json").as_os_str(),
    ]);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
}

#[test]
fn scan_of_a_missing_tree_fails_with_the_io_code() {
    let out = egraph(["scan", "/nonexistent/egraph-tree", "--out", "/tmp/egraph-never"]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).starts_with("io:"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
