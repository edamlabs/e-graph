//! Each adapter against a real repository: our scan of the pinned checkout against Archify's graph of it.
//!
//! The checkouts are downloaded, never committed (`make fetch` → `tests/resources/domains/code/repos/`, or `EGRAPH_REPOS`), so
//! every test here is ignored by default and run by `make parity`. A missing checkout fails; it never passes.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss,
    reason = "a failed read or lookup is the test failing; set sizes are far below 2^52"
)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use code::adapters;
use code::engine::Code;
use engine::Source;
use kernel::hash::sha256;
use kernel::model::graph::{Graph, Node};

/// Lowest agreement (Jaccard) each set may show: the bars of `tests/acceptance/repos/parity.mjs`.
const BARS: [(&str, f64); 4] = [("modules", 1.0), ("files", 1.0), ("functions", 0.99), ("imports", 0.98)];

fn home() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn checkout(name: &str) -> PathBuf {
    let root = std::env::var_os("EGRAPH_REPOS")
        .map_or_else(|| home().join("tests/resources/domains/code/repos"), PathBuf::from);
    let at = root.join(name);
    assert!(at.is_dir(), "{} is missing: run `make fetch`", at.display());
    at
}

fn metric(node: &Node, key: &str) -> f64 {
    node.metrics.get(key).copied().unwrap_or(0.0)
}

/// The comparable sets of a graph: modules with their label, files with module and size, functions with measures,
/// import pairs.
fn sets(graph: &Graph) -> [BTreeSet<String>; 4] {
    let by: HashMap<&str, &Node> = graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let parent = |n: &Node| by[n.parent.as_deref().unwrap()].name.clone();
    let module = |n: &Node| {
        std::iter::successors(Some(n), |at| at.parent.as_deref().map(|id| by[id]))
            .find(|at| at.label == "Module")
            .unwrap()
            .name
            .clone()
    };
    let of = |label: &str, key: &dyn Fn(&Node) -> String| -> BTreeSet<String> {
        graph.nodes.iter().filter(|n| n.label == label).map(key).collect()
    };
    [
        of("Module", &|n| {
            format!("{}|{}", n.name, n.props.as_ref().unwrap()["label"].as_str().unwrap())
        }),
        of("File", &|n| format!("{}|{}|{}", n.name, module(n), metric(n, "loc"))),
        of("Function", &|n| {
            let m = |key| metric(n, key);
            format!(
                "{}|{}|{}|{}|{}|{}",
                parent(n),
                n.name,
                m("order"),
                m("complexity"),
                m("nesting"),
                m("length")
            )
        }),
        graph
            .edges
            .iter()
            .map(|e| format!("{}|{}", by[e.from.as_str()].name, by[e.to.as_str()].name))
            .collect(),
    ]
}

/// What a node is, whatever id its graph gave it: a module by its name, a file by its path, a function by its file,
/// name and line.
fn stable(graph: &Graph) -> HashMap<&str, String> {
    let by: HashMap<&str, &Node> = graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    graph
        .nodes
        .iter()
        .map(|n| {
            let key = match n.label.as_str() {
                "Function" => format!(
                    "{}|{}|{}",
                    by[n.parent.as_deref().unwrap()].name,
                    n.name,
                    metric(n, "order")
                ),
                _ => n.name.clone(),
            };
            (n.id.as_str(), format!("{}:{key}", n.label))
        })
        .collect()
}

/// The signals of a graph: each as `id|kind|severity|title`, and for each id what it names (its nodes, then its
/// edges as file pairs) by stable key.
fn signals(graph: &Graph) -> (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>) {
    let keys = stable(graph);
    let names = |ids: &[String]| -> BTreeSet<String> { ids.iter().map(|id| keys[id.as_str()].clone()).collect() };
    let each = graph.signals.iter();
    (
        each.clone()
            .map(|s| {
                format!(
                    "{}|{}|{:?}|{}",
                    s.id,
                    s.kind,
                    s.severity,
                    s.message.clone().unwrap_or_default()
                )
            })
            .collect(),
        each.map(|s| {
            let edges = s
                .edges
                .iter()
                .map(|[a, b]| format!("{} -> {}", keys[a.as_str()], keys[b.as_str()]));
            (s.id.clone(), names(&s.nodes).into_iter().chain(edges).collect())
        })
        .collect(),
    )
}

/// What differs between the signals of two graphs: the signal keys against a Jaccard bar of 1, and, for every id both
/// have, what it names.
fn signals_short(ours: &Graph, theirs: &Graph) -> Vec<String> {
    let ((a, a_names), (b, b_names)) = (signals(ours), signals(theirs));
    let both = a.intersection(&b).count() as f64;
    let all = (a.len() + b.len()) as f64 - both;
    let agreement = if all == 0.0 { 1.0 } else { both / all };
    let first = |x: &BTreeSet<String>, y: &BTreeSet<String>| x.difference(y).take(5).cloned().collect::<Vec<_>>();
    let apart: Vec<String> = a_names
        .iter()
        .filter(|(id, names)| b_names.get(*id).is_some_and(|other| other != *names))
        .take(5)
        .map(|(id, names)| {
            let other = &b_names[id];
            format!(
                "{id}: only ours {:?}, only theirs {:?}",
                names.difference(other).take(3).collect::<Vec<_>>(),
                other.difference(names).take(3).collect::<Vec<_>>()
            )
        })
        .collect();
    [
        (agreement < 1.0).then(|| {
            format!(
                "signals {agreement:.4} < 1: only ours {:?}, only theirs {:?}",
                first(&a, &b),
                first(&b, &a)
            )
        }),
        (!apart.is_empty()).then(|| format!("signal nodes differ: {apart:?}")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The nodes whose locator misses the file on disk: a file under another digest, a function whose range is not UTF-8
/// bytes of its file.
fn unlocated(root: &Path, graph: &Graph) -> Vec<String> {
    graph
        .nodes
        .iter()
        .filter_map(|n| Some((n, n.source.as_ref()?)))
        .filter(|(_, source)| {
            let bytes = fs::read(root.join(source["uri"].as_str().unwrap())).unwrap();
            let span = |key: &str| source["range"][key].as_u64().map(|at| usize::try_from(at).unwrap());
            match source.get("range") {
                None => source["hash"] != sha256(&bytes).as_str(),
                // ### No offsets is right only where the file is not UTF-8: its parsed text is not its bytes.
                Some(_) => {
                    span("start")
                        .zip(span("end"))
                        .map_or(std::str::from_utf8(&bytes).is_ok(), |(start, end)| {
                            bytes
                                .get(start..end)
                                .is_none_or(|text| std::str::from_utf8(text).is_err())
                        })
                }
            }
        })
        .map(|(n, _)| n.id.clone())
        .take(5)
        .collect()
}

/// Scan `repo` (under `scope`) reading `language` (its extensions, comma-separated), validate, and hold each set to its bar against Archify's graph.
fn parity(repo: &str, scope: &str, language: &str) {
    let extensions: Vec<String> = language.split(',').map(str::to_owned).collect();
    let emit = engine::run(&Code::of(&extensions), &checkout(repo).join(scope)).unwrap();
    kernel::validate(&emit.graph, &emit.view).unwrap();
    let theirs: Graph = serde_json::from_str(
        &fs::read_to_string(
            home()
                .join("tests/resources/domains/code/archify")
                .join(repo)
                .join("graph.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let findings = signals_short(&emit.graph, &theirs);
    let (ours, theirs) = (sets(&emit.graph), sets(&theirs));
    let short: Vec<String> = BARS
        .iter()
        .zip(ours.iter().zip(&theirs))
        .filter_map(|(&(set, bar), (a, b))| {
            let both = a.intersection(b).count() as f64;
            let all = (a.len() + b.len()) as f64 - both;
            let agreement = if all == 0.0 { 1.0 } else { both / all };
            let only =
                |x: &BTreeSet<String>, y: &BTreeSet<String>| x.difference(y).take(5).cloned().collect::<Vec<_>>();
            (agreement < bar).then(|| {
                format!(
                    "{set} {agreement:.4} < {bar}: only ours {:?}, only theirs {:?}",
                    only(a, b),
                    only(b, a)
                )
            })
        })
        .chain(findings)
        .collect();
    assert!(short.is_empty(), "{repo}: {}", short.join("\n"));
    let unlocated = unlocated(&checkout(repo).join(scope), &emit.graph);
    assert!(
        unlocated.is_empty(),
        "{repo}: a locator that misses its file: {unlocated:?}"
    );
}

/// Scan `repo` (under `scope`) reading the comma-separated `language`, validate it, and hold it to what no reference
/// graph can: at least `floor` files, functions and import edges, no function ending before it starts (read from the
/// adapters' own facts: the graph's length saturates at one line) and no (file, name, line) twice.
fn integrity(repo: &str, scope: &str, language: &str, floor: [usize; 3]) {
    let root = checkout(repo).join(scope);
    let extensions: Vec<String> = language.split(',').map(str::to_owned).collect();
    let emit = engine::run(&Code::of(&extensions), &root).unwrap();
    kernel::validate(&emit.graph, &emit.view).unwrap();
    let by: HashMap<&str, &Node> = emit.graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let functions: Vec<&Node> = emit.graph.nodes.iter().filter(|n| n.label == "Function").collect();
    let files: Vec<&Node> = emit.graph.nodes.iter().filter(|n| n.label == "File").collect();
    let seen = [files.len(), functions.len(), emit.graph.edges.len()];
    assert!(
        seen.iter().zip(floor).all(|(&got, least)| got >= least),
        "{repo}: files, functions, edges {seen:?} below the floor {floor:?}"
    );
    let mut twice = HashSet::new();
    let doubled: Vec<String> = functions
        .iter()
        .map(|n| format!("{}|{}|{}", n.parent.as_deref().unwrap(), n.name, metric(n, "order")))
        .filter(|key| !twice.insert(key.clone()))
        .take(5)
        .collect();
    assert!(doubled.is_empty(), "{repo}: a function twice: {doubled:?}");
    let with_functions: HashSet<&str> = functions.iter().map(|n| n.parent.as_deref().unwrap()).collect();
    let backwards: Vec<String> = with_functions
        .iter()
        .map(|id| by[id].name.as_str())
        .flat_map(|path| {
            let text = fs::read_to_string(root.join(path)).unwrap();
            let language = adapters::of(path).unwrap();
            let facts = language.parse(&Source::new(path, text));
            facts
                .functions
                .into_iter()
                .filter(|f| f.end < f.line)
                .map(|f| format!("{path}:{} {}", f.line, f.name))
                .collect::<Vec<_>>()
        })
        .take(5)
        .collect();
    assert!(backwards.is_empty(), "{repo}: ends before it starts: {backwards:?}");
    let unlocated = unlocated(&root, &emit.graph);
    assert!(
        unlocated.is_empty(),
        "{repo}: a locator that misses its file: {unlocated:?}"
    );
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn python_django() {
    parity("django", "", "py");
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn go_gin() {
    parity("gin", "", "go");
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn rust_e_law() {
    parity("e-law", "", "rs");
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn c_redis() {
    integrity("redis", "src", "c,h", [200, 5900, 520]);
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn typescript_hono() {
    parity("hono", "", "js,mjs,cjs,jsx,ts,mts,cts,tsx");
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn cpp_json() {
    integrity("json", "", "cpp,hpp", [400, 4680, 290]);
}

#[test]
#[ignore = "needs the pinned checkout: make fetch, then make parity"]
fn java_gson() {
    parity("gson", "", "java");
}
