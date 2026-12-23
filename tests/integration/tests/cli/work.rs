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

use crate::support::bin::egraph as bin;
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
        let status = Command::new(bin())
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
        let mut child = Command::new(bin())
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
    let status = Command::new(bin())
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
fn a_finished_job_leaves_no_zombie_under_the_door() {
    let sandbox = Sandbox::new("zombie");
    let door = sandbox.door(&["--annotators", &sandbox.annotators("0", ""), "--jobs", &sandbox.jobs()]);
    let id = door.job("POST", &format!("{ASK}&async=true"));
    door.ended(&id);
    let zombies = || {
        children_of(u64::from(door.child.id()))
            .into_iter()
            .filter(|&child| !alive(child))
            .collect::<Vec<_>>()
    };
    let until = Instant::now() + Duration::from_secs(3);
    while !zombies().is_empty() && Instant::now() < until {
        sleep(Duration::from_millis(50));
    }
    assert!(
        zombies().is_empty(),
        "the door never reaped its worker: {:?}",
        zombies()
    );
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
        door.request("GET", &format!("/jobs/{id}/result")).1,
        door.request("GET", &target).1,
        "inline and async content are one text, not only one value"
    );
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

/// The acceptance of the cascade work, on django. It needs the pinned checkout (`make fetch`, or `EGRAPH_REPOS`), so
/// every test here is ignored by default and run by `make cascade`. A missing checkout fails; it never passes.
mod django {
    use std::collections::{BTreeSet, HashMap};
    use std::fmt::Write as _;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use crate::cli::work::{Door, alive, bin};

    /// The least a package must weigh to stand for "a large subtree". Django's largest package is `django/db`, with a
    /// little over 3 400 nodes: the graph has 10 500 in all, and tests are left out of it, so no package reaches 5 000.
    const LEAST: usize = 3_000;
    /// A batch no load reaches: the batch is then the load's share per worker, derived whole.
    const DERIVED: usize = 1_000_000;
    /// A batch below any share: the batch stays what was fixed.
    const FIXED: usize = 64;
    const REPS: usize = 3;
    const NAP_CANCEL: &str = "0.05";

    /// One tuning of the engine, named for the report.
    struct Tuned {
        name: &'static str,
        workers: usize,
        batch: usize,
    }

    const TUNINGS: [Tuned; 4] = [
        Tuned {
            name: "workers 1, batch from load",
            workers: 1,
            batch: DERIVED,
        },
        Tuned {
            name: "workers 16, batch from load",
            workers: 16,
            batch: DERIVED,
        },
        Tuned {
            name: "workers 1, batch 64",
            workers: 1,
            batch: FIXED,
        },
        Tuned {
            name: "workers 16, batch 64",
            workers: 16,
            batch: FIXED,
        },
    ];

    static DOORS: AtomicUsize = AtomicUsize::new(0);

    /// Django scanned by the engine, in a directory of its own removed when dropped.
    struct Django {
        dir: PathBuf,
        checkout: PathBuf,
    }

    impl Django {
        fn scan() -> Self {
            let repos = std::env::var_os("EGRAPH_REPOS").map_or_else(
                || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/resources/domains/code/repos"),
                PathBuf::from,
            );
            let checkout = repos.join("django");
            assert!(checkout.is_dir(), "{} is missing: make fetch", checkout.display());
            let dir = std::env::temp_dir().join(format!("egraph-django-{}", std::process::id()));
            drop(fs::remove_dir_all(&dir));
            fs::create_dir_all(&dir).unwrap();
            let status = Command::new(bin())
                .arg("scan")
                .arg(&checkout)
                .args(["--language", "py", "--out"])
                .arg(dir.join("out"))
                .status()
                .unwrap();
            assert!(status.success());
            Self { dir, checkout }
        }

        /// A door over django, with the tally probe asleep `nap` seconds per call and the tuning given, and jobs kept
        /// in a directory of its own.
        fn door(&self, nap: &str, workers: usize, batch: usize, inline_limit: usize) -> Door {
            let n = DOORS.fetch_add(1, Ordering::Relaxed);
            let probe = format!(
                "{}/../../tests/resources/annotators/tally.py",
                env!("CARGO_MANIFEST_DIR")
            );
            let toml = self.dir.join(format!("a{n}.toml"));
            fs::write(
                &toml,
                format!(
                    "[[annotator]]\ncommand = [\"python3\", {probe:?}, {nap:?}]\n\n[tuning]\nworkers = {workers}\nbatch = {batch}\ninline_limit = {inline_limit}\n"
                ),
            )
            .unwrap();
            let arg = |p: &Path| p.display().to_string();
            Door::start(
                &[
                    "--graph",
                    &arg(&self.dir.join("out/graph.json")),
                    "--view",
                    &arg(&self.dir.join("out/view.json")),
                    "--root",
                    &arg(&self.checkout),
                    "--annotators",
                    &arg(&toml),
                    "--jobs",
                    &arg(&self.dir.join(format!("jobs{n}"))),
                ],
                &self.dir,
            )
        }

        /// The largest package, by its load, and that load: what the door itself says a subtree weighs.
        fn largest(&self, door: &Door) -> (String, usize) {
            let graph: Value = serde_json::from_slice(&fs::read(self.dir.join("out/graph.json")).unwrap()).unwrap();
            let (id, nodes) = graph["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|node| node["label"] == json!("Module"))
                .map(|node| node["id"].as_str().unwrap().to_owned())
                .map(|id| {
                    let nodes = load(door, &id);
                    (id, nodes)
                })
                .max_by_key(|(_, nodes)| *nodes)
                .unwrap();
            assert!(nodes >= LEAST, "{id} weighs {nodes}, under {LEAST}");
            (id, nodes)
        }
    }

    impl Drop for Django {
        fn drop(&mut self) {
            drop(fs::remove_dir_all(&self.dir));
        }
    }

    fn load(door: &Door, node: &str) -> usize {
        let (code, load) = door.json("GET", &format!("/load?node={node}&depth=subtree"));
        assert_eq!(code, 200, "{load}");
        usize::try_from(load["nodes"].as_u64().unwrap()).unwrap()
    }

    fn annotate(node: &str) -> String {
        format!("/annotate?node={node}&depth=subtree&ns=probe.tally")
    }

    fn content(node: &str) -> String {
        format!("/content?node={node}&depth=subtree")
    }

    /// The text an inline ask answers.
    fn inline(door: &Door, target: &str) -> String {
        let (code, body) = door.request(if target.starts_with("/annotate") { "POST" } else { "GET" }, target);
        assert_eq!(code, 200, "{}", &body[..body.len().min(300)]);
        body
    }

    /// The text of the job an async ask started, once it is done.
    fn asynchronous(door: &Door, target: &str) -> String {
        let id = door.job(
            if target.starts_with("/annotate") { "POST" } else { "GET" },
            &format!("{target}&async=true"),
        );
        let ended = door.ended(&id);
        assert_eq!(ended["state"], json!("done"), "{ended}");
        let (code, body) = door.request("GET", &format!("/jobs/{id}/result"));
        assert_eq!(code, 200);
        body
    }

    /// Every process and its parent.
    fn parents() -> HashMap<u64, u64> {
        fs::read_dir("/proc")
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u64>().ok())
            .filter_map(|pid| Some((pid, stat(pid)?.1)))
            .collect()
    }

    /// The process group and the parent of `pid`, while it lives.
    fn stat(pid: u64) -> Option<(u64, u64)> {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let mut rest = stat.rsplit_once(')')?.1.split_whitespace().skip(1);
        let parent = rest.next()?.parse().ok()?;
        Some((rest.next()?.parse().ok()?, parent))
    }

    /// `pid` and everything below it.
    fn tree(pid: u64) -> BTreeSet<u64> {
        let parents = parents();
        let mut seen = BTreeSet::from([pid]);
        loop {
            let more: Vec<u64> = parents
                .iter()
                .filter(|(child, parent)| seen.contains(parent) && !seen.contains(child))
                .map(|(child, _)| *child)
                .collect();
            if more.is_empty() {
                return seen;
            }
            seen.extend(more);
        }
    }

    fn resident_kib(pid: u64) -> u64 {
        fs::read_to_string(format!("/proc/{pid}/status")).map_or(0, |status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmRSS:"))
                .and_then(|kib| kib.trim().trim_end_matches("kB").trim().parse().ok())
                .unwrap_or(0)
        })
    }

    /// What a stretch of work cost: its wall time, the peak of the resident memory of the door and everything below
    /// it, summed (sampled every 10 ms, so a floor), and every process that was ever seen below the door.
    struct Cost {
        wall: Duration,
        peak_kib: u64,
        seen: BTreeSet<u64>,
    }

    /// Stops the sampler when dropped, so a work that panics ends the test instead of hanging its scope.
    struct Stop<'a>(&'a AtomicBool);

    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    fn measured<T>(door: u64, work: impl FnOnce() -> T) -> (T, Cost) {
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        std::thread::scope(|scope| {
            let sampler = scope.spawn(|| {
                let (mut peak_kib, mut seen) = (0, BTreeSet::new());
                while !stop.load(Ordering::Relaxed) {
                    let below = tree(door);
                    peak_kib = peak_kib.max(below.iter().map(|&pid| resident_kib(pid)).sum());
                    seen.extend(below);
                    sleep(Duration::from_millis(10));
                }
                (peak_kib, seen)
            });
            let guard = Stop(&stop);
            let out = work();
            let wall = started.elapsed();
            drop(guard);
            let (peak_kib, seen) = sampler.join().unwrap();
            (out, Cost { wall, peak_kib, seen })
        })
    }

    fn pid_of(door: &Door) -> u64 {
        u64::from(door.child.id())
    }

    /// Every node of the slice holds the size of its own subtree: the cascade against the core's load.
    fn assert_sizes(door: &Door, document: &str) {
        let document: Value = serde_json::from_str(document).unwrap();
        let nodes = document["nodes"].as_object().unwrap();
        nodes.iter().for_each(|(id, layers)| {
            assert_eq!(layers["size"], json!(load(door, id)), "the size of {id}");
        });
    }

    #[test]
    #[ignore = "needs the pinned checkout: make fetch, then make cascade"]
    fn django_inline_and_async_runs_are_the_same_bytes_under_every_tuning() {
        let django = Django::scan();
        let probe = django.door("0", 0, 256, usize::MAX);
        let (top, nodes) = django.largest(&probe);
        drop(probe);
        let mut reference: Option<(String, String)> = None;
        for tuned in &TUNINGS {
            let door = django.door("0", tuned.workers, tuned.batch, nodes);
            let (sync, job) = (inline(&door, &annotate(&top)), asynchronous(&door, &annotate(&top)));
            assert_eq!(sync, job, "{}: inline and async differ", tuned.name);
            let (text, text_job) = (inline(&door, &content(&top)), asynchronous(&door, &content(&top)));
            assert_eq!(text, text_job, "{}: inline and async content differ", tuned.name);
            let (first, first_text) = reference.get_or_insert_with(|| {
                assert_sizes(&door, &sync);
                (sync.clone(), text.clone())
            });
            assert_eq!(&sync, first, "{}: the annotation depends on the tuning", tuned.name);
            assert_eq!(&text, first_text, "{}: the content depends on the tuning", tuned.name);
        }
    }

    #[test]
    #[ignore = "needs the pinned checkout: make fetch, then make cascade"]
    fn django_above_the_inline_limit_is_refused_unless_async() {
        let django = Django::scan();
        let probe = django.door("0", 0, 256, usize::MAX);
        let (top, nodes) = django.largest(&probe);
        let whole = inline(&probe, &annotate(&top));
        drop(probe);
        let door = django.door("0", 4, FIXED, nodes - 1);
        for (method, target) in [("POST", annotate(&top)), ("GET", content(&top))] {
            let (code, refusal) = door.json(method, &target);
            assert_eq!(
                (code, refusal["code"].as_str()),
                (413, Some("too-large")),
                "{target}: {refusal}"
            );
        }
        assert_eq!(
            asynchronous(&door, &annotate(&top)),
            whole,
            "async runs what inline refuses"
        );
        let (code, _) = django.door("0", 4, FIXED, nodes).request("POST", &annotate(&top));
        assert_eq!(code, 200, "a load equal to the limit is inline");
    }

    #[test]
    #[ignore = "needs the pinned checkout: make fetch, then make cascade"]
    fn django_cancelled_mid_run_leaves_no_process_and_a_resubmit_is_whole() {
        let django = Django::scan();
        let probe = django.door("0", 0, 256, usize::MAX);
        let (top, _) = django.largest(&probe);
        let whole = inline(&probe, &annotate(&top));
        drop(probe);
        let door = django.door(NAP_CANCEL, 4, FIXED, usize::MAX);
        let before = tree(pid_of(&door));
        let (id, cost) = measured(pid_of(&door), || {
            let id = door.job("POST", &format!("{}&async=true", annotate(&top)));
            let until = Instant::now() + Duration::from_secs(15);
            let status = loop {
                let (_, status) = door.json("GET", &format!("/jobs/{id}"));
                let begun = status["state"] == json!("running") && status["progress"].as_f64().is_some_and(|p| p > 0.0);
                assert!(Instant::now() < until, "the job never began: {status}");
                if begun {
                    break status;
                }
                sleep(Duration::from_millis(20));
            };
            assert!(
                status["progress"].as_f64().unwrap() < 1.0,
                "cancelled too late: {status}"
            );
            let worker = status["pid"].as_u64().unwrap();
            let group = stat(worker).unwrap().0;
            let (code, cancelled) = door.json("DELETE", &format!("/jobs/{id}"));
            assert_eq!((code, cancelled["state"].as_str()), (200, Some("cancelled")));
            assert!(!alive(worker), "the worker is gone");
            let until = Instant::now() + Duration::from_secs(3);
            while parents().keys().any(|&pid| stat(pid).is_some_and(|(g, _)| g == group)) && Instant::now() < until {
                sleep(Duration::from_millis(20));
            }
            assert!(
                parents()
                    .keys()
                    .all(|&pid| stat(pid).is_none_or(|(g, _)| g != group || !alive(pid))),
                "a process of the job's group is alive"
            );
            id
        });
        let spawned: Vec<_> = cost.seen.difference(&before).copied().collect();
        assert!(
            spawned.len() > 1,
            "the sampler saw the worker and its probes: {spawned:?}"
        );
        let living: Vec<_> = spawned
            .iter()
            .filter(|&&pid| alive(pid))
            .map(|pid| {
                let cmd = fs::read_to_string(format!("/proc/{pid}/cmdline")).unwrap_or_default();
                (pid, cmd.replace('\0', " "), stat(*pid))
            })
            .collect();
        assert!(living.is_empty(), "a process the job spawned is alive: {living:?}");
        let (_, cancelled) = door.json("GET", &format!("/jobs/{id}"));
        assert_eq!(cancelled["state"], json!("cancelled"));
        assert_eq!(
            asynchronous(&door, &annotate(&top)),
            whole,
            "the resubmit equals the uncancelled run"
        );
    }

    fn median<T: Ord + Copy>(mut values: Vec<T>) -> T {
        values.sort();
        values[values.len() / 2]
    }

    #[test]
    #[ignore = "needs the pinned checkout: make fetch, then make cascade"]
    #[allow(clippy::print_stdout, reason = "the cost table is the output of this test")]
    fn django_cost_of_every_tuning_is_measured() {
        let django = Django::scan();
        let probe = django.door("0", 0, 256, usize::MAX);
        let (top, nodes) = django.largest(&probe);
        drop(probe);
        let mut table = format!(
            "django `{top}`: {nodes} nodes, median of {REPS}, wall in ms, peak = door + worker + probes resident, MiB\n\n| tuning | inline ms | inline MiB | async ms | async MiB | idle door MiB |\n|---|---|---|---|---|---|\n"
        );
        for tuned in &TUNINGS {
            let rows: Vec<_> = (0..REPS)
                .map(|_| {
                    let door = django.door("0", tuned.workers, tuned.batch, nodes);
                    sleep(Duration::from_millis(200));
                    let idle = resident_kib(pid_of(&door));
                    let (sync, hot) = measured(pid_of(&door), || inline(&door, &annotate(&top)));
                    let (job, cold) = measured(pid_of(&door), || asynchronous(&door, &annotate(&top)));
                    assert_eq!(sync, job, "{}", tuned.name);
                    (hot, cold, idle)
                })
                .collect();
            let wall =
                |pick: fn(&(Cost, Cost, u64)) -> &Cost| median(rows.iter().map(|r| pick(r).wall.as_millis()).collect());
            let peak =
                |pick: fn(&(Cost, Cost, u64)) -> &Cost| median(rows.iter().map(|r| pick(r).peak_kib).collect()) / 1024;
            writeln!(
                table,
                "| {} | {} | {} | {} | {} | {} |",
                tuned.name,
                wall(|r| &r.0),
                peak(|r| &r.0),
                wall(|r| &r.1),
                peak(|r| &r.1),
                median(rows.iter().map(|r| r.2).collect()) / 1024,
            )
            .unwrap();
        }
        println!("{table}");
        let report = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.ergon/reports/cascade");
        fs::create_dir_all(&report).unwrap();
        fs::write(report.join("cost.md"), table).unwrap();
    }
}
