//! Each adapter against a real repository: our scan of the pinned checkout against Archify's graph of it.
//!
//! The checkouts are downloaded, never committed (`make fetch` → `tests/resources/repos/`, or `EGRAPH_REPOS`), so
//! every test here is ignored by default and run by `make parity`. A missing checkout fails; it never passes.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_precision_loss,
    reason = "a failed read or lookup is the test failing; set sizes are far below 2^52"
)]

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;

use egraph_code::engine::Code;
use egraph_core::model::graph::{Graph, Node};

/// Lowest agreement (Jaccard) each set may show: the bars of `tools/repos/parity.mjs`.
const BARS: [(&str, f64); 4] = [("modules", 1.0), ("files", 1.0), ("functions", 0.99), ("imports", 0.98)];

fn home() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn checkout(name: &str) -> PathBuf {
    let root = std::env::var_os("EGRAPH_REPOS").map_or_else(|| home().join("tests/resources/repos"), PathBuf::from);
    let at = root.join(name);
    assert!(at.is_dir(), "{} is missing: run `make fetch`", at.display());
    at
}

fn metric(node: &Node, key: &str) -> f64 {
    node.metrics.get(key).copied().unwrap_or(0.0)
}

/// The comparable sets of a graph: modules, files with module and size, functions with measures, import pairs.
fn sets(graph: &Graph) -> [BTreeSet<String>; 4] {
    let by: HashMap<&str, &Node> = graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let parent = |n: &Node| by[n.parent.as_deref().unwrap()].name.clone();
    let of = |label: &str, key: &dyn Fn(&Node) -> String| -> BTreeSet<String> {
        graph.nodes.iter().filter(|n| n.label == label).map(key).collect()
    };
    [
        of("Module", &|n| match n.name.as_str() {
            "" => n.props.as_ref().unwrap()["label"].as_str().unwrap().to_owned(),
            name => name.to_owned(),
        }),
        of("File", &|n| format!("{}|{}|{}", n.name, parent(n), metric(n, "loc"))),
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

/// Scan `repo` (under `scope`) reading `language` (its extensions, comma-separated), validate, and hold each set to its bar against Archify's graph.
fn parity(repo: &str, scope: &str, language: &str) {
    let extensions: Vec<String> = language.split(',').map(str::to_owned).collect();
    let emit = egraph_engine::run(&Code::of(&extensions), &checkout(repo).join(scope)).unwrap();
    egraph_core::validate(&emit.graph, &emit.view).unwrap();
    let theirs: Graph = serde_json::from_str(
        &fs::read_to_string(home().join("tests/resources/archify").join(repo).join("graph.json")).unwrap(),
    )
    .unwrap();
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
        .collect();
    assert!(short.is_empty(), "{repo}: {}", short.join("\n"));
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
fn typescript_hono() {
    parity("hono", "", "js,mjs,cjs,jsx,ts,mts,cts,tsx");
}
