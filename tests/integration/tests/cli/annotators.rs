//! The binary end to end with Python probes: direct annotators in the scan, jobs with ids, merge, cancel, failures.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::needless_for_each,
    reason = "a failed spawn or lookup is the test failing; a test walks its fixtures as it likes"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

fn egraph(args: &[&str], threads: Option<&str>) -> Output {
    let mut command = Command::new(crate::support::bin::egraph());
    command.args(args);
    threads.iter().for_each(|n| {
        command.env("RAYON_NUM_THREADS", n);
    });
    command.output().unwrap()
}

fn ok(output: &Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout.clone()).unwrap()
}

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        crate::support::bin::egraph();
        let root = std::env::temp_dir().join(format!("cli-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let tree = root.join("tree/pkg");
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join("a.py"), "import pkg.b\n\ndef one():\n    return 1\n").unwrap();
        fs::write(tree.join("b.py"), "def two():\n    return 2\n").unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn arg(&self, name: &str) -> String {
        self.path(name).display().to_string()
    }

    fn annotators(&self, name: &str, entries: &[(&str, &[&str], Option<u64>)]) -> String {
        let text = entries
            .iter()
            .map(|(file, extra, timeout)| {
                let probe = format!("{}/../../tests/resources/annotators/{file}", env!("CARGO_MANIFEST_DIR"));
                let command: Vec<String> = ["python3", probe.as_str()]
                    .iter()
                    .chain(extra.iter())
                    .map(|part| format!("{part:?}"))
                    .collect();
                format!(
                    "[[annotator]]\ncommand = [{}]\n{}\n",
                    command.join(", "),
                    timeout.map_or_else(String::new, |t| format!("timeout_ms = {t}"))
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(self.path(name), text).unwrap();
        self.arg(name)
    }

    fn scan(&self, out: &str, annotators: Option<&str>, threads: Option<&str>) -> Output {
        let (tree, out) = (self.arg("tree"), self.arg(out));
        let mut args = vec!["scan", tree.as_str(), "--language", "py", "--out", out.as_str()];
        annotators
            .iter()
            .for_each(|a| args.extend(["--annotators", a, "--preload", "*"]));
        egraph(&args, threads)
    }

    fn graph(&self, out: &str) -> Value {
        serde_json::from_slice(&fs::read(self.path(out).join("graph.json")).unwrap()).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn without_annotations(mut graph: Value) -> Value {
    ["namespaces", "annotations", "annotationErrors"].iter().for_each(|k| {
        graph.as_object_mut().unwrap().remove(*k);
    });
    graph
}

fn job_ids(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(|line| {
            serde_json::from_str::<Value>(line).unwrap()["id"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

fn state(dir: &str, id: &str) -> Value {
    serde_json::from_str(&ok(&egraph(&["jobs", "status", id, "--dir", dir], None))).unwrap()
}

fn until_ended(dir: &str, id: &str) -> Value {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until {
        let status = state(dir, id);
        if ["done", "failed", "cancelled"].contains(&status["state"].as_str().unwrap()) {
            return status;
        }
        sleep(Duration::from_millis(50));
    }
    panic!("the job never ended");
}

fn alive(pid: u64) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
        && !fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| s.rsplit_once(')').is_some_and(|(_, r)| r.trim_start().starts_with('Z')))
}

fn running_with(needle: &str) -> bool {
    fs::read_dir("/proc").unwrap().filter_map(Result::ok).any(|entry| {
        fs::read(entry.path().join("cmdline")).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(needle))
    })
}

#[test]
fn a_direct_annotator_in_the_scan_changes_only_annotations() {
    let sandbox = Sandbox::new("direct");
    ok(&sandbox.scan("plain", None, None));
    let file = sandbox.annotators("a.toml", &[("chars.py", &[], None)]);
    ok(&sandbox.scan("annotated", Some(&file), None));
    let annotated = sandbox.graph("annotated");
    assert_eq!(
        without_annotations(annotated.clone()),
        without_annotations(sandbox.graph("plain"))
    );
    assert_eq!(annotated["namespaces"][0]["name"], json!("probe.chars"));
    assert!(annotated["annotations"]["nodes"].as_object().unwrap().len() >= 4);
    let projected = sandbox.arg("projection.json");
    ok(&egraph(
        &[
            "project",
            "--graph",
            &sandbox.arg("annotated/graph.json"),
            "--view",
            &sandbox.arg("annotated/view.json"),
            "--out",
            &projected,
        ],
        None,
    ));
    let projection: Value = serde_json::from_slice(&fs::read(projected).unwrap()).unwrap();
    assert!(
        projection["containers"][0]["rollup"]["probe.chars"]["chars"]
            .as_f64()
            .unwrap()
            > 0.0
    );
}

#[test]
fn two_runs_threads_and_file_order_give_the_same_bytes() {
    let sandbox = Sandbox::new("bytes");
    let forward = sandbox.annotators("f.toml", &[("chars.py", &[], None), ("crash.py", &[], None)]);
    let reverse = sandbox.annotators("r.toml", &[("crash.py", &[], None), ("chars.py", &[], None)]);
    let runs = [
        ("one", &forward, None),
        ("two", &forward, Some("1")),
        ("three", &forward, Some("8")),
        ("four", &reverse, None),
    ];
    runs.iter().for_each(|(out, file, threads)| {
        ok(&sandbox.scan(out, Some(file), *threads));
    });
    let bytes = |out: &str| fs::read(sandbox.path(out).join("graph.json")).unwrap();
    runs.iter()
        .skip(1)
        .for_each(|(out, ..)| assert_eq!(bytes("one"), bytes(out), "{out}"));
}

#[test]
fn a_crash_and_a_hang_are_records_and_leave_nothing_running() {
    let sandbox = Sandbox::new("failures");
    let file = sandbox.annotators(
        "a.toml",
        &[
            ("crash.py", &["u-failures"], None),
            ("hang.py", &["u-failures"], Some(400)),
            ("chars.py", &[], None),
        ],
    );
    ok(&sandbox.scan("out", Some(&file), None));
    let graph = sandbox.graph("out");
    let errors = graph["annotationErrors"].as_array().unwrap();
    let kinds: Vec<(&str, &str)> = errors
        .iter()
        .map(|e| (e["namespace"].as_str().unwrap(), e["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(kinds, vec![("probe.crash", "error"), ("probe.hang", "timeout")]);
    assert!(
        graph["annotations"]["nodes"]
            .as_object()
            .unwrap()
            .values()
            .all(|l| l.get("probe.chars").is_some())
    );
    assert!(!running_with("u-failures"), "a probe is still running");
}

#[test]
fn a_job_is_submitted_at_once_runs_to_done_and_merges() {
    let sandbox = Sandbox::new("job");
    let file = sandbox.annotators("a.toml", &[("chars.py", &[], None), ("slow.py", &["4.0"], None)]);
    let started = Instant::now();
    let scanned = ok(&sandbox.scan("out", Some(&file), None));
    assert!(
        started.elapsed() < Duration::from_millis(3000),
        "the scan waited for the job"
    );
    let ids = job_ids(&scanned);
    assert_eq!(ids.len(), 1);
    let dir = sandbox.arg("out");
    assert!(["queued", "running"].contains(&state(&dir, &ids[0])["state"].as_str().unwrap()));
    let ended = until_ended(&dir, &ids[0]);
    assert_eq!(ended["state"], json!("done"));
    let document = sandbox.path("result.json");
    fs::write(
        &document,
        ok(&egraph(&["jobs", "result", &ids[0], "--dir", &dir], None)),
    )
    .unwrap();
    ok(&egraph(
        &[
            "annotate",
            "--graph",
            &sandbox.arg("out/graph.json"),
            "--doc",
            &document.display().to_string(),
            "--out",
            &sandbox.arg("merged.json"),
        ],
        None,
    ));
    let merged: Value = serde_json::from_slice(&fs::read(sandbox.path("merged.json")).unwrap()).unwrap();
    assert!(merged["annotations"]["graph"]["probe.slow"]["nodes"].as_u64().unwrap() > 0);
    let again = job_ids(&ok(&sandbox.scan("out", Some(&file), None)));
    assert_eq!(again, ids, "the same job is one job");
}

#[test]
fn cancel_ends_the_job_cancelled_and_nothing_stays_alive() {
    let sandbox = Sandbox::new("cancel");
    let file = sandbox.annotators("a.toml", &[("slow.py", &["59.5"], None)]);
    let dir = sandbox.arg("out");
    let graph = sandbox.arg("out/graph.json");
    ok(&sandbox.scan("out", None, None));
    let submitted = ok(&egraph(
        &[
            "jobs",
            "submit",
            "--graph",
            &graph,
            "--annotators",
            &file,
            "--dir",
            &dir,
        ],
        None,
    ));
    let id = job_ids(&submitted).remove(0);
    let deadline = Instant::now() + Duration::from_secs(10);
    while state(&dir, &id)["state"] != json!("running") && Instant::now() < deadline {
        sleep(Duration::from_millis(50));
    }
    sleep(Duration::from_millis(300));
    let pid = state(&dir, &id)["pid"].as_u64().unwrap();
    assert!(alive(pid));
    let cancelled: Value = serde_json::from_str(&ok(&egraph(&["jobs", "cancel", &id, "--dir", &dir], None))).unwrap();
    assert_eq!(cancelled["state"], json!("cancelled"));
    assert!(!alive(pid), "the worker is gone");
    let deadline = Instant::now() + Duration::from_secs(3);
    while running_with("59.5") && Instant::now() < deadline {
        sleep(Duration::from_millis(50));
    }
    assert!(!running_with("59.5"), "the probe is gone");
    assert_eq!(state(&dir, &id)["state"], json!("cancelled"));
}

fn submit(sandbox: &Sandbox, file: &str, extra: &[&str]) -> Vec<String> {
    let (graph, dir) = (sandbox.arg("out/graph.json"), sandbox.arg("out"));
    let mut args = vec!["jobs", "submit", "--graph", &graph, "--annotators", file, "--dir", &dir];
    args.extend(extra);
    job_ids(&ok(&egraph(&args, None)))
}

fn result(sandbox: &Sandbox, id: &str) -> Value {
    let dir = sandbox.arg("out");
    assert_eq!(until_ended(&dir, id)["state"], json!("done"));
    serde_json::from_str(&ok(&egraph(&["jobs", "result", id, "--dir", &dir], None))).unwrap()
}

/// The id of the node that is the whole of the file named `name`.
fn file_node(graph: &Value, name: &str) -> String {
    graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| {
            let source = &n["source"];
            source["uri"].as_str().is_some_and(|uri| uri.ends_with(name)) && source.get("range").is_none()
        })
        .map(|n| n["id"].as_str().unwrap().to_owned())
        .unwrap()
}

/// The node `top` and the nodes whose parent it is, as the graph lists them.
fn under<'g>(graph: &'g Value, top: &str) -> Vec<&'g Value> {
    graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["id"] == json!(top) || n["parent"] == json!(top))
        .collect()
}

#[test]
fn a_job_over_a_subtree_gets_exact_content_and_writes_only_its_nodes() {
    let sandbox = Sandbox::new("slice");
    let file = sandbox.annotators("a.toml", &[("text.py", &[], None)]);
    ok(&sandbox.scan("out", None, None));
    let graph = sandbox.graph("out");
    let (b, root) = (file_node(&graph, "b.py"), sandbox.arg("tree"));
    let slice = ["--node", &b, "--depth", "subtree", "--root", &root];
    let ids = submit(&sandbox, &file, &slice);
    assert_eq!(submit(&sandbox, &file, &slice), ids, "the same slice is one job");
    assert_ne!(
        submit(&sandbox, &file, &["--root", &root]),
        ids,
        "the whole graph is another"
    );
    let document = result(&sandbox, &ids[0]);
    let nodes = document["nodes"].as_object().unwrap();
    let below = under(&graph, &b);
    assert!(below.len() > 1);
    let mut wanted: Vec<&str> = below.iter().map(|n| n["id"].as_str().unwrap()).collect();
    wanted.sort_unstable();
    assert_eq!(nodes.keys().map(String::as_str).collect::<Vec<_>>(), wanted);
    below
        .iter()
        .filter(|n| n["source"].get("range").is_some())
        .for_each(|n| {
            let range = &n["source"]["range"];
            let size = range["end"].as_u64().unwrap() - range["start"].as_u64().unwrap();
            assert_eq!(nodes[n["id"].as_str().unwrap()]["bytes"], json!(size), "{n}");
        });
}

#[test]
fn a_file_edited_after_the_scan_gives_no_content_and_a_record() {
    let sandbox = Sandbox::new("stale");
    let file = sandbox.annotators("a.toml", &[("text.py", &[], None)]);
    ok(&sandbox.scan("out", None, None));
    let graph = sandbox.graph("out");
    fs::write(sandbox.path("tree/pkg/b.py"), "# edited\ndef two():\n    return 2\n").unwrap();
    let ids = submit(&sandbox, &file, &["--root", &sandbox.arg("tree")]);
    let document = result(&sandbox, &ids[0]);
    let nodes = document["nodes"].as_object().unwrap();
    assert!(nodes.contains_key(&file_node(&graph, "a.py")));
    assert!(
        under(&graph, &file_node(&graph, "b.py"))
            .iter()
            .all(|n| !nodes.contains_key(n["id"].as_str().unwrap()))
    );
    let record = &document["errors"][0];
    assert_eq!(
        (record["kind"].as_str(), record["target"].as_str()),
        (Some("refused"), Some("source:pkg/b.py"))
    );
    assert!(record["message"].as_str().unwrap().contains("stale"));
}

#[test]
fn a_scan_hands_its_root_to_the_jobs_it_submits() {
    let sandbox = Sandbox::new("scanroot");
    let file = sandbox.annotators("a.toml", &[("text.py", &[], None)]);
    let ids = job_ids(&ok(&sandbox.scan("out", Some(&file), None)));
    let document = result(&sandbox, &ids[0]);
    assert!(document["errors"].as_array().is_none_or(Vec::is_empty), "{document}");
    assert!(!document["nodes"].as_object().unwrap().is_empty());
}
