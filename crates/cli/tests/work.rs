//! `egraph serve` runs work on demand: `/annotate` and `/content` inline or as jobs, `/jobs`. A live door over HTTP, a
//! stdio cascade probe, real worker processes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers: a failed spawn, read or parse is the test failing"
)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_egraph");
const TOP: &str = "module:pkg";
const ASK: &str = "/annotate?node=module:pkg&depth=subtree&ns=probe.tally";

/// A scanned tree and the files a door is started over; removed when dropped.
struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("egraph-work-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let tree = root.join("tree/pkg");
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join("a.py"), "import pkg.b\n\ndef one():\n    return 1\n").unwrap();
        fs::write(tree.join("b.py"), "def two():\n    return 2\n").unwrap();
        let sandbox = Self { root };
        let status = Command::new(BIN)
            .args([
                "scan",
                &sandbox.arg("tree"),
                "--language",
                "py",
                "--out",
                &sandbox.arg("out"),
            ])
            .status()
            .unwrap();
        assert!(status.success());
        sandbox
    }

    fn arg(&self, name: &str) -> String {
        self.root.join(name).display().to_string()
    }

    /// An `annotators.toml` with the tally probe asleep `nap` seconds per call, and the `[tuning]` table `tuning`.
    fn annotators(&self, nap: &str, tuning: &str) -> String {
        let probe = format!(
            "{}/../../tests/resources/annotators/tally.py",
            env!("CARGO_MANIFEST_DIR")
        );
        fs::write(
            self.root.join("a.toml"),
            format!("[[annotator]]\ncommand = [\"python3\", {probe:?}, {nap:?}]\n\n[tuning]\n{tuning}\n"),
        )
        .unwrap();
        self.arg("a.toml")
    }

    /// A door over the scanned graph, reading content from its tree, with `extra` arguments.
    fn door(&self, extra: &[&str]) -> Door {
        let (graph, view, tree) = (self.arg("out/graph.json"), self.arg("out/view.json"), self.arg("tree"));
        Door::start(
            &[&["--graph", &graph, "--view", &view, "--root", &tree], extra].concat(),
            &self.root,
        )
    }

    fn jobs(&self) -> String {
        self.arg("jobs")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// A live `egraph serve` on an ephemeral port, killed by its own handle when dropped.
struct Door {
    child: Child,
    address: String,
}

impl Door {
    fn start(args: &[&str], cwd: &Path) -> Self {
        let mut child = Command::new(BIN)
            .args(["serve", "--port", "0"])
            .args(args)
            .current_dir(cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().strip_prefix("listening http://").expect(&line).to_owned();
        Self { child, address }
    }

    /// Status and body of a request.
    fn request(&self, method: &str, target: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        write!(
            stream,
            "{method} {target} HTTP/1.1\r\nHost: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            self.address
        )
        .unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), body.to_owned())
    }

    /// Status and lowercased headers of the `OPTIONS` a browser sends before a cross-origin `POST` or `DELETE`.
    fn preflight(&self, target: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        write!(
            stream,
            "OPTIONS {target} HTTP/1.1\r\nHost: {}\r\nOrigin: http://viewer.test\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: content-type\r\nConnection: close\r\n\r\n",
            self.address
        )
        .unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        let (head, _) = raw.split_once("\r\n\r\n").unwrap();
        (
            head.split(' ').nth(1).unwrap().parse().unwrap(),
            head.to_ascii_lowercase(),
        )
    }

    fn json(&self, method: &str, target: &str) -> (u16, Value) {
        let (status, body) = self.request(method, target);
        (status, serde_json::from_str(&body).expect(&body))
    }

    /// The id of the job an async ask answered with.
    fn job(&self, method: &str, target: &str) -> String {
        let (status, answer) = self.json(method, target);
        assert_eq!(status, 202, "{answer}");
        answer["job"].as_str().unwrap().to_owned()
    }

    /// The status of a job once it ended.
    fn ended(&self, id: &str) -> Value {
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until {
            let (status, answer) = self.json("GET", &format!("/jobs/{id}"));
            assert_eq!(status, 200, "{answer}");
            if ["done", "failed", "cancelled"].contains(&answer["state"].as_str().unwrap()) {
                return answer;
            }
            sleep(Duration::from_millis(50));
        }
        panic!("the job never ended");
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn alive(pid: u64) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
        s.rsplit_once(')')
            .is_some_and(|(_, r)| !r.trim_start().starts_with('Z'))
    })
}

/// The processes whose parent is `pid`.
fn children_of(pid: u64) -> Vec<u64> {
    fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u64>().ok())
        .filter(|&child| {
            fs::read_to_string(format!("/proc/{child}/stat")).is_ok_and(|stat| {
                stat.rsplit_once(')')
                    .and_then(|(_, rest)| rest.split_whitespace().nth(1))
                    .is_some_and(|parent| parent == pid.to_string())
            })
        })
        .collect()
}

#[test]
fn inline_and_async_runs_of_one_ask_are_the_same_document() {
    let sandbox = Sandbox::new("same");
    let door = sandbox.door(&["--annotators", &sandbox.annotators("0", ""), "--jobs", &sandbox.jobs()]);
    let (code, inline) = door.request("POST", ASK);
    assert_eq!(code, 200, "{inline}");
    let id = door.job("POST", &format!("{ASK}&async=true"));
    let ended = door.ended(&id);
    assert_eq!(
        (ended["state"].as_str(), ended["progress"].as_f64()),
        (Some("done"), Some(1.0))
    );
    let (code, result) = door.request("GET", &format!("/jobs/{id}/result"));
    assert_eq!(code, 200);
    assert_eq!(result, inline, "one ask, one document, run inline or as a job");
    let document: Value = serde_json::from_str(&inline).unwrap();
    let (_, load) = door.json("GET", &format!("/load?node={TOP}&depth=subtree"));
    assert_eq!(
        document["nodes"][TOP]["size"], load["nodes"],
        "the top sees its children's sizes, and only them"
    );
    assert_eq!(document["digest"].as_str().map(str::len), Some(64));
}

#[test]
fn a_job_result_merges_into_the_graph() {
    let sandbox = Sandbox::new("merge");
    let door = sandbox.door(&["--annotators", &sandbox.annotators("0", ""), "--jobs", &sandbox.jobs()]);
    let id = door.job("POST", &format!("{ASK}&async=true"));
    door.ended(&id);
    let (_, result) = door.request("GET", &format!("/jobs/{id}/result"));
    fs::write(sandbox.root.join("doc.json"), result).unwrap();
    let merged = sandbox.arg("merged.json");
    let status = Command::new(BIN)
        .args(["annotate", "--graph", &sandbox.arg("out/graph.json"), "--doc"])
        .arg(sandbox.arg("doc.json"))
        .args(["--out", &merged])
        .status()
        .unwrap();
    assert!(status.success());
    let merged: Value = serde_json::from_slice(&fs::read(merged).unwrap()).unwrap();
    assert_eq!(merged["annotations"]["nodes"][TOP]["probe.tally"]["size"], json!(5));
}

#[test]
fn a_door_serves_the_jobs_of_a_graph_it_merged_documents_into() {
    let sandbox = Sandbox::new("docs");
    let seed = sandbox.root.join("seed.json");
    let graph = sandbox.arg("out/graph.json");
    let door = sandbox.door(&["--annotators", &sandbox.annotators("0", ""), "--jobs", &sandbox.jobs()]);
    let id = door.job("POST", &format!("{ASK}&async=true"));
    door.ended(&id);
    let (_, mut document) = door.json("GET", &format!("/jobs/{id}/result"));
    document["namespace"] = json!({ "name": "seed.note", "version": "1", "provenance": "seed" });
    fs::write(&seed, document.to_string()).unwrap();
    let (view, tree) = (sandbox.arg("out/view.json"), sandbox.arg("tree"));
    let merged = Door::start(
        &[
            "--graph",
            &graph,
            "--view",
            &view,
            "--root",
            &tree,
            "--doc",
            seed.to_str().unwrap(),
            "--annotators",
            &sandbox.annotators("0", ""),
            "--jobs",
            &sandbox.arg("other"),
        ],
        &sandbox.root,
    );
    let (code, inline) = merged.request("POST", ASK);
    assert_eq!(code, 200, "{inline}");
    let again = merged.job("POST", &format!("{ASK}&async=true"));
    assert_eq!(merged.ended(&again)["state"], json!("done"));
    assert_eq!(merged.request("GET", &format!("/jobs/{again}/result")).1, inline);
}

#[test]
fn a_load_above_the_inline_limit_is_refused_unless_it_is_async() {
    let sandbox = Sandbox::new("limit");
    let door = sandbox.door(&[
        "--annotators",
        &sandbox.annotators("0", "inline_limit = 3"),
        "--jobs",
        &sandbox.jobs(),
    ]);
    let (code, refusal) = door.json("POST", ASK);
    assert_eq!((code, refusal["code"].as_str()), (413, Some("too-large")), "{refusal}");
    let (code, _) = door.request("POST", &format!("/annotate?node={TOP}&ns=probe.tally"));
    assert_eq!(code, 200, "one node is under the limit");
    let id = door.job("POST", &format!("{ASK}&async=true"));
    assert_eq!(door.ended(&id)["state"], json!("done"));
    let small = door.job("POST", &format!("/annotate?node={TOP}&ns=probe.tally&async=true"));
    assert_eq!(
        door.ended(&small)["state"],
        json!("done"),
        "async answers a job even for one node"
    );
    let (code, refusal) = door.json("GET", &format!("/content?node={TOP}&depth=subtree"));
    assert_eq!((code, refusal["code"].as_str()), (413, Some("too-large")), "{refusal}");
}

#[test]
fn cancelling_a_sleeping_job_ends_it_cancelled_and_leaves_no_process() {
    let sandbox = Sandbox::new("cancel");
    let door = sandbox.door(&[
        "--annotators",
        &sandbox.annotators("59.5", ""),
        "--jobs",
        &sandbox.jobs(),
    ]);
    let id = door.job("POST", &format!("{ASK}&async=true"));
    let until = Instant::now() + Duration::from_secs(10);
    let status = loop {
        let (_, status) = door.json("GET", &format!("/jobs/{id}"));
        if (status["state"] == json!("running") && !children_of(status["pid"].as_u64().unwrap()).is_empty())
            || Instant::now() > until
        {
            break status;
        }
        sleep(Duration::from_millis(50));
    };
    let pid = status["pid"].as_u64().unwrap();
    let probes = children_of(pid);
    assert!(alive(pid) && !probes.is_empty(), "{status}");
    let (code, cancelled) = door.json("DELETE", &format!("/jobs/{id}"));
    assert_eq!((code, cancelled["state"].as_str()), (200, Some("cancelled")));
    assert!(!alive(pid), "the worker is gone");
    let until = Instant::now() + Duration::from_secs(3);
    while probes.iter().any(|&p| alive(p)) && Instant::now() < until {
        sleep(Duration::from_millis(50));
    }
    assert!(probes.iter().all(|&p| !alive(p)), "the probe is gone");
    let (code, refusal) = door.json("GET", &format!("/jobs/{id}/result"));
    assert_eq!((code, refusal["code"].as_str()), (409, Some("not-ready")), "{refusal}");
}

#[test]
fn the_refusals_have_their_code_and_status() {
    let sandbox = Sandbox::new("refusals");
    let (bare, full) = (
        sandbox.door(&[]),
        sandbox.door(&["--annotators", &sandbox.annotators("0", ""), "--jobs", &sandbox.jobs()]),
    );
    let without_jobs = sandbox.door(&["--annotators", &sandbox.annotators("0", "")]);
    let cases = [
        (&bare, "POST", ASK, 404, "no-annotators"),
        (
            &full,
            "POST",
            "/annotate?node=module:pkg&ns=nobody",
            404,
            "unknown-annotator",
        ),
        (
            &full,
            "POST",
            "/annotate?node=nowhere&ns=probe.tally",
            404,
            "unknown-node",
        ),
        (&without_jobs, "POST", &format!("{ASK}&async=true"), 404, "no-jobs"),
        (
            &without_jobs,
            "GET",
            &format!("/content?node={TOP}&async=true"),
            404,
            "no-jobs",
        ),
        (&full, "GET", "/jobs/nope", 404, "unknown-job"),
        (&full, "GET", "/jobs/nope/result", 404, "unknown-job"),
        (&full, "DELETE", "/jobs/nope", 404, "unknown-job"),
        (&without_jobs, "GET", "/jobs/nope", 404, "no-jobs"),
    ];
    for (door, method, target, status, code) in &cases {
        let (got, refusal) = door.json(method, target);
        assert_eq!(
            (got, refusal["code"].as_str()),
            (*status, Some(*code)),
            "{method} {target}: {refusal}"
        );
        assert!(refusal["message"].is_string());
    }
}

#[test]
fn async_content_is_the_content_the_door_answers_inline() {
    let sandbox = Sandbox::new("content");
    let door = sandbox.door(&["--jobs", &sandbox.jobs()]);
    let target = format!("/content?node={TOP}&depth=subtree");
    let (code, inline) = door.json("GET", &target);
    assert_eq!(code, 200, "{inline}");
    assert_eq!(inline["content"].as_object().unwrap().len(), 4, "{inline}");
    let id = door.job("GET", &format!("{target}&async=true"));
    assert_eq!(door.ended(&id)["state"], json!("done"));
    let (code, result) = door.json("GET", &format!("/jobs/{id}/result"));
    assert_eq!((code, &result), (200, &inline));
    assert_eq!(
        door.job("GET", &format!("{target}&async=true")),
        id,
        "the same ask is one job"
    );
}

#[test]
fn async_content_without_a_root_is_refused() {
    let sandbox = Sandbox::new("noroot");
    let (graph, view) = (sandbox.arg("out/graph.json"), sandbox.arg("out/view.json"));
    let door = Door::start(
        &["--graph", &graph, "--view", &view, "--jobs", &sandbox.jobs()],
        &sandbox.root,
    );
    let (code, refusal) = door.json("GET", &format!("/content?node={TOP}&async=true"));
    assert_eq!((code, refusal["code"].as_str()), (404, Some("no-root")), "{refusal}");
}

#[test]
fn a_door_lists_the_annotators_it_offers_and_whether_it_keeps_jobs() {
    let sandbox = Sandbox::new("list");
    let full = sandbox.door(&["--annotators", &sandbox.annotators("0", ""), "--jobs", &sandbox.jobs()]);
    let (code, offered) = full.json("GET", "/annotators");
    assert_eq!(code, 200, "{offered}");
    assert_eq!(
        offered,
        json!({
            "annotators": [{ "name": "probe.tally", "scope": "node", "cascade": "up", "content": "none" }],
            "jobs": true,
        })
    );
    let bare = sandbox.door(&[]);
    assert_eq!(
        bare.json("GET", "/annotators").1,
        json!({ "annotators": [], "jobs": false })
    );
}

#[test]
fn a_browser_may_preflight_a_post_and_a_delete() {
    let sandbox = Sandbox::new("cors");
    let door = sandbox.door(&[]);
    let (code, head) = door.preflight(ASK);
    assert_eq!(code, 204, "{head}");
    assert!(head.contains("access-control-allow-origin: *"), "{head}");
    assert!(head.contains("access-control-allow-headers: content-type"), "{head}");
    let methods = head
        .lines()
        .find_map(|line| line.strip_prefix("access-control-allow-methods: "))
        .unwrap();
    assert_eq!(
        methods.split(", ").collect::<std::collections::BTreeSet<_>>(),
        ["delete", "get", "post"].into_iter().collect()
    );
}
