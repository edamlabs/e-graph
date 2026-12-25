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
    Command::new(crate::support::bin::egraph()).args(args).output().unwrap()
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
fn scan_of_the_filesystem_domain_writes_what_the_engine_emits_under_the_same_options() {
    let root = scratch("scan-files");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(root.join(".env"), "KEY=1\n").unwrap();
    fs::write(root.join("logo.png"), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    let out = scratch("scan-files-out");
    let scan = egraph([
        OsStr::new("scan"),
        root.as_os_str(),
        OsStr::new("--domain"),
        OsStr::new("filesystem"),
        OsStr::new("--hidden"),
        OsStr::new("--tokens"),
        OsStr::new("o200k"),
        OsStr::new("--out"),
        out.as_os_str(),
    ]);
    assert!(scan.status.success(), "{}", String::from_utf8_lossy(&scan.stderr));
    let domain = filesystem::engine::Filesystem::default()
        .with_hidden(true)
        .with_count(filesystem::facts::Count::O200k);
    let emit = engine::run(&domain, &root).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&fs::read(out.join("graph.json")).unwrap()).unwrap();
    assert_eq!(written, serde_json::to_value(&emit.graph).unwrap());
    assert!(written.to_string().contains("\"file:.env\""));
    let view: serde_json::Value = serde_json::from_slice(&fs::read(out.join("view.json")).unwrap()).unwrap();
    assert_eq!(view, serde_json::to_value(&emit.view).unwrap());
}

/// The graph `egraph scan <root> --domain <domain>` writes, without its title and the root names it gives.
fn scanned(root: &Path, domain: &str, out: &str) -> serde_json::Value {
    let out = scratch(out);
    let scan = egraph([
        OsStr::new("scan"),
        root.as_os_str(),
        OsStr::new("--domain"),
        OsStr::new(domain),
        OsStr::new("--out"),
        out.as_os_str(),
    ]);
    assert!(scan.status.success(), "{}", String::from_utf8_lossy(&scan.stderr));
    let mut graph: serde_json::Value = serde_json::from_slice(&fs::read(out.join("graph.json")).unwrap()).unwrap();
    graph.as_object_mut().unwrap().remove("title");
    graph["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|node| node["parent"].is_null())
        .for_each(|root| root["name"] = serde_json::Value::Null);
    graph
}

#[test]
fn scan_of_a_file_writes_in_every_domain_the_graph_of_a_folder_holding_it_alone() {
    let cases = [
        ("code", "lib.rs", "pub fn f() { g() }\nfn g() {}\n"),
        ("filesystem", "Makefile", "all:\n\ttrue\n"),
        (
            "ontology",
            "o.ttl",
            "@prefix owl: <http://www.w3.org/2002/07/owl#> . @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             <http://x/A> a owl:Class . <http://x/B> a owl:Class ; rdfs:subClassOf <http://x/A> .\n",
        ),
    ];
    for (domain, name, body) in cases {
        let alone = scratch(&format!("scan-alone-{domain}"));
        let crowd = scratch(&format!("scan-crowd-{domain}"));
        let _ = fs::remove_dir_all(&alone);
        let _ = fs::remove_dir_all(&crowd);
        fs::create_dir_all(&alone).unwrap();
        fs::create_dir_all(crowd.join("sub")).unwrap();
        fs::write(alone.join(name), body).unwrap();
        fs::write(crowd.join(name), body).unwrap();
        fs::write(crowd.join("sub/other.rs"), "fn other() {}\n").unwrap();
        let folder = scanned(&alone, domain, &format!("scan-alone-{domain}-out"));
        let file = scanned(&crowd.join(name), domain, &format!("scan-file-{domain}-out"));
        assert_eq!(file, folder, "{domain}");
        assert!(file["nodes"].as_array().unwrap().len() > 1, "{domain}: {file}");
    }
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

fn annotate(graph: &Path, docs: &[&str], out: &Path) -> Output {
    let docs: Vec<PathBuf> = docs.iter().map(|d| contracts(&format!("annotated/{d}"))).collect();
    let mut args: Vec<&OsStr> = vec![OsStr::new("annotate"), OsStr::new("--graph"), graph.as_os_str()];
    args.extend(docs.iter().flat_map(|d| [OsStr::new("--doc"), d.as_os_str()]));
    args.extend([OsStr::new("--out"), out.as_os_str()]);
    egraph(args)
}

fn committed(name: &str) -> String {
    fs::read_to_string(contracts(&format!("annotated/{name}"))).unwrap()
}

#[test]
fn annotate_merges_the_documents_into_the_committed_graph_in_either_order() {
    for (i, docs) in [
        ["risk.annotation.json", "tags.annotation.json"],
        ["tags.annotation.json", "risk.annotation.json"],
    ]
    .iter()
    .enumerate()
    {
        let written = scratch(&format!("annotated-{i}.json"));
        let out = annotate(&contracts("graph.json"), docs, &written);
        assert!(out.status.success(), "{}", stderr(&out));
        assert_eq!(fs::read_to_string(&written).unwrap(), committed("graph.json"));
    }
}

#[test]
fn annotate_refuses_a_namespace_that_already_has_its_writer() {
    let again = annotate(
        &contracts("annotated/graph.json"),
        &["risk.annotation.json"],
        &scratch("never-annotated.json"),
    );
    assert_eq!(again.status.code(), Some(1));
    assert!(
        stderr(&again).starts_with("duplicate-namespace: "),
        "{}",
        stderr(&again)
    );
}

#[test]
fn annotate_refuses_a_graph_that_is_not_the_one_the_document_read() {
    let other = scratch("other-graph.json");
    let text = fs::read_to_string(contracts("graph.json")).unwrap();
    fs::write(&other, text.replace("Minimal example", "Another")).unwrap();
    let out = annotate(&other, &["risk.annotation.json"], &scratch("never-annotated.json"));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).starts_with("digest-mismatch: "), "{}", stderr(&out));
}

fn relabel(rules: &str, out: &Path) -> Output {
    let doc = out.with_extension("rules.json");
    fs::write(&doc, rules).unwrap();
    egraph([
        OsStr::new("relabel"),
        contracts("graph.json").as_os_str(),
        OsStr::new("--rules"),
        doc.as_os_str(),
        OsStr::new("--out"),
        out.as_os_str(),
    ])
}

#[test]
fn relabel_writes_the_renamed_graph_and_reports_the_unused_keys() {
    let written = scratch("relabeled.json");
    let out = relabel(
        r#"{"schema":"relabel/0.1","nodes":{"Function":"Method","Trait":"T"},"edges":{"imports":"DEPENDS"}}"#,
        &written,
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stderr(&out), "unused node label: Trait\n");
    let graph: serde_json::Value = serde_json::from_str(&fs::read_to_string(&written).unwrap()).unwrap();
    let labels = |key: &str| -> std::collections::BTreeSet<String> {
        graph[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["label"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(labels("nodes"), ["File", "Method", "Module"].map(String::from).into());
    assert_eq!(labels("edges"), ["DEPENDS"].map(String::from).into());
}

#[test]
fn relabel_refuses_a_label_renamed_to_nothing() {
    let written = scratch("never-relabeled.json");
    let out = relabel(r#"{"schema":"relabel/0.1","nodes":{"File":""}}"#, &written);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).starts_with("empty-label: "), "{}", stderr(&out));
}

#[test]
fn the_annotated_graph_validates_and_projects_to_the_committed_projection() {
    let graph = contracts("annotated/graph.json");
    assert!(validate(&graph).status.success());
    let written = scratch("annotated-projection.json");
    let out = egraph([
        OsStr::new("project"),
        OsStr::new("--graph"),
        graph.as_os_str(),
        OsStr::new("--view"),
        contracts("annotated/view.json").as_os_str(),
        OsStr::new("--out"),
        written.as_os_str(),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(&written).unwrap(), committed("projection.json"));
}

fn project_with(strategy: &str, out: &Path) -> Output {
    let (graph, view) = (contracts("graph.json"), contracts("view.json"));
    egraph([
        OsStr::new("project"),
        OsStr::new("--graph"),
        graph.as_os_str(),
        OsStr::new("--view"),
        view.as_os_str(),
        OsStr::new("--strategy"),
        OsStr::new(strategy),
        OsStr::new("--out"),
        out.as_os_str(),
    ])
}

#[test]
fn project_draws_the_strategy_asked_over_the_views() {
    let written = scratch("projection-containment.json");
    let out = project_with(r#"{"type":"containment"}"#, &written);
    assert!(out.status.success(), "{}", stderr(&out));
    let projection: serde_json::Value = serde_json::from_str(&fs::read_to_string(&written).unwrap()).unwrap();
    assert_eq!(projection["strategy"], "containment");
}

#[test]
fn project_refuses_a_strategy_outside_the_contract() {
    let out = project_with(r#"{"type":"radial"}"#, &scratch("projection-radial.json"));
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("unknown variant `radial`"), "{}", stderr(&out));
}
