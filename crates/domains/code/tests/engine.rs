//! The code engine end to end: a small tree on disk becomes a graph the core accepts.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use egraph_code::engine::Code;
use egraph_core::model::graph::Graph;

fn scan(name: &str, files: &[(&str, &str)]) -> Graph {
    let root: PathBuf = std::env::temp_dir().join(format!("egraph-code-{name}-{}", std::process::id()));
    for (path, text) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    let emit = egraph_engine::run(&Code::of(&[]), &root).unwrap();
    fs::remove_dir_all(&root).unwrap();
    egraph_core::validate(&emit.graph, &emit.view).unwrap();
    emit.graph
}

fn names(graph: &Graph, label: &str) -> Vec<String> {
    graph
        .nodes
        .iter()
        .filter(|n| n.label == label)
        .map(|n| format!("{}<{}", n.name, n.parent.clone().unwrap_or_default()))
        .collect()
}

#[test]
fn files_group_by_directory_depth_package_boundary_and_root() {
    let graph = scan(
        "modules",
        &[
            ("main.py", "import app.core.deep.x\n"),
            ("app/__init__.py", ""),
            ("app/core/deep/x.py", "def f(): pass\n"),
            ("free/core/deep/w.py", ""),
            ("tools/misc/y.py", ""),
            ("lib/pyproject.toml", ""),
            ("lib/src/z.py", ""),
        ],
    );
    assert_eq!(
        names(&graph, "Module"),
        ["app<", "free/core<", "lib<", "<", "tools/misc<"]
    );
    assert!(names(&graph, "File").contains(&"lib/src/z.py<module:lib".to_owned()));
    assert_eq!(names(&graph, "Function"), ["f<file:app/core/deep/x.py"]);
    let edges = graph
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        edges,
        [
            ("file:main.py", "file:app/__init__.py"),
            ("file:main.py", "file:app/core/deep/x.py")
        ]
    );
}

#[test]
fn module_labels_keep_the_fewest_trailing_segments_no_other_module_shares() {
    let graph = scan(
        "labels",
        &[("a/x/m.py", ""), ("b/x/m.py", ""), ("a/y/m.py", ""), ("top.py", "")],
    );
    let labels = graph
        .nodes
        .iter()
        .filter(|n| n.label == "Module")
        .map(|n| format!("{}={}", n.name, n.props.as_ref().unwrap()["label"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(labels, ["a/x=a/x", "a/y=y", "b/x=b/x", "=top.py"]);
}

#[test]
fn tests_and_excluded_trees_stay_out_of_the_graph_but_tests_still_resolve() {
    let graph = scan(
        "kinds",
        &[
            ("pkg/a.py", "from pkg.tests import helper\n"),
            ("pkg/tests/helper.py", ""),
            ("pkg/node_modules/x.py", ""),
            ("pkg/vendor/v.py", ""),
        ],
    );
    assert_eq!(names(&graph, "File"), ["pkg/a.py<module:pkg"]);
    assert_eq!(graph.edges, []);
}
