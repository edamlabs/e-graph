//! Every strategy of the catalogue (spec 04 §4) draws a whole, well-formed forest on real code: the Archify datasets
//! of the registry and our own scan of the kernel, unfolded so the containment nests. The link split is the one the
//! viewer's consistency check reads: inside links, branches and threads add up to the links.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed read, scan or projection is the test failing"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use code::engine::Code;
use kernel::model::graph::Graph;
use kernel::model::projection::Projection;
use kernel::model::view::{Cut, Strategy, View};

fn home() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every Archify dataset of the registry, sorted by name, then our own scan of `crates/kernel`.
fn cases() -> Vec<(String, Graph, View)> {
    let root = home().join("tests/resources/domains/code/archify");
    let mut names: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut cases: Vec<(String, Graph, View)> = names
        .into_iter()
        .map(|name| {
            let read = |file: &str| fs::read_to_string(root.join(&name).join(file)).unwrap();
            let graph = serde_json::from_str(&read("graph.json")).unwrap();
            let view = serde_json::from_str(&read("view.json")).unwrap();
            (name, graph, view)
        })
        .collect();
    let scan = engine::run(&Code::of(&[]), &home().join("crates/kernel")).unwrap();
    cases.push(("kernel".to_owned(), scan.graph, scan.view));
    cases
}

/// The catalogue over a view's own relations.
fn catalogue(view: &View) -> Vec<Strategy> {
    let Strategy::DependencyLayers { relations, .. } = &view.strategy else {
        panic!("a code view orders by its relations");
    };
    vec![
        view.strategy.clone(),
        Strategy::Containment,
        Strategy::Flow {
            relations: relations.clone(),
        },
        Strategy::Communities {
            relations: relations.clone(),
        },
    ]
}

/// One trunk, itself a root; every container reaches its root through `treeParent`, at rank 0 there; a root carries no
/// branch; every thread names two containers; inside links, branches and threads add up to the links.
fn assert_whole(projection: &Projection, label: &str) {
    let containers = &projection.containers;
    let n = containers.len();
    let trunks: Vec<usize> = (0..n).filter(|&i| containers[i].trunk).collect();
    assert_eq!(trunks.len(), usize::from(n > 0), "{label}: one trunk");
    for &t in &trunks {
        assert_eq!(containers[t].tree_parent.0, None, "{label}: the trunk is a root");
    }
    for (i, c) in containers.iter().enumerate() {
        let top = std::iter::successors(Some(i), |&v| containers[v].tree_parent.0)
            .take(n + 1)
            .last()
            .unwrap();
        assert_eq!(
            containers[top].tree_parent.0, None,
            "{label}: {} hangs in a cycle",
            c.id
        );
        assert_eq!(c.root, top, "{label}: {} names its root", c.id);
        assert_eq!(
            containers[top].rank, 0,
            "{label}: root {} at rank 0",
            containers[top].id
        );
        assert!(
            c.tree_parent.0.is_some() || c.branch_weight.0 == 0.0,
            "{label}: root {} has a branch",
            c.id
        );
    }
    assert!(
        projection.threads.iter().all(|t| t.from < n && t.to < n),
        "{label}: a thread out of range"
    );
    let links: f64 = projection.links.iter().map(|l| l.weight.0).sum();
    let stats = &projection.stats;
    assert_eq!(
        stats.inside_links.0 + stats.branch_links.0 + stats.thread_links.0,
        links,
        "{label}: the link split the viewer checks"
    );
}

#[test]
fn every_strategy_draws_a_whole_forest_on_real_code() {
    let mut nested = false;
    for (name, graph, view) in cases() {
        let unfolded = View {
            limits: None,
            ..view.clone()
        };
        let baseline = kernel::project(&graph, &unfolded, &Cut::default()).unwrap();
        nested |= baseline.containers.iter().any(|c| c.depth > 0);
        let ids = |p: &Projection| p.containers.iter().map(|c| c.id.clone()).collect::<BTreeSet<_>>();
        for strategy in catalogue(&view) {
            let label = format!("{name} · {}", strategy.name());
            let view = View {
                strategy,
                ..unfolded.clone()
            };
            let projection = kernel::project(&graph, &view, &Cut::default()).unwrap();
            assert!(
                ids(&projection).is_superset(&ids(&baseline)),
                "{label}: a container hidden"
            );
            assert_whole(&projection, &label);
        }
    }
    assert!(nested, "no case nests: containment is untested");
}
