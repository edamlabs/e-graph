//! The code engine end to end: a small tree on disk becomes a graph the core accepts.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use code::engine::Code;
use engine::Emit;
use kernel::model::graph::Graph;
use kernel::model::view::Cut;
use serde_json::{Value, json};

fn read(code: &Code, name: &str, files: &[(&str, &str)]) -> Emit {
    let root: PathBuf = std::env::temp_dir().join(format!("code-{name}-{}", std::process::id()));
    for (path, text) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    let emit = engine::run(code, &root).unwrap();
    fs::remove_dir_all(&root).unwrap();
    kernel::validate(&emit.graph, &emit.view).unwrap();
    emit
}

fn scan(name: &str, files: &[(&str, &str)]) -> Graph {
    read(&Code::of(&[]), name, files).graph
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
fn two_modules_that_slug_to_one_id_stay_two_and_the_rest_keep_their_ids() {
    let graph = scan(
        "collision",
        &[("free/core/a.py", ""), ("free-core/b.py", ""), ("plain/c.py", "")],
    );
    let ids = graph
        .nodes
        .iter()
        .filter(|n| n.label == "Module")
        .map(|n| (n.name.clone(), n.id.clone()))
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 3, "{ids:?}");
    let unique = ids.iter().map(|(_, id)| id).collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), 3, "{ids:?}");
    assert!(
        ids.contains(&("plain".to_owned(), "module:plain".to_owned())),
        "{ids:?}"
    );
    assert!(
        ids.iter()
            .filter(|(name, _)| name.starts_with("free"))
            .all(|(_, id)| id.starts_with("module:free-core-")),
        "{ids:?}"
    );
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

/// `id name<parent` of every container below a module, by label `Directory`.
fn directories(graph: &Graph) -> Vec<String> {
    graph
        .nodes
        .iter()
        .filter(|n| n.label == "Directory")
        .map(|n| {
            format!(
                "{} {} {}",
                n.id,
                n.name,
                n.props.as_ref().unwrap()["label"].as_str().unwrap()
            ) + &format!("<{}", n.parent.clone().unwrap_or_default())
        })
        .collect()
}

#[test]
fn directories_nest_under_their_module_and_a_file_hangs_from_its_deepest_one() {
    let graph = scan(
        "nesting",
        &[
            ("pkg/a/x.py", ""),
            ("pkg/a/b/y.py", ""),
            ("pkg/a/b/c/z.py", ""),
            ("pkg/a/d/w.py", ""),
        ],
    );
    assert_eq!(
        directories(&graph),
        [
            "dir:pkg-a/b b b<module:pkg-a",
            "dir:pkg-a/b/c c c<dir:pkg-a/b",
            "dir:pkg-a/d d d<module:pkg-a",
        ]
    );
    assert_eq!(
        names(&graph, "File"),
        [
            "pkg/a/b/c/z.py<dir:pkg-a/b/c",
            "pkg/a/b/y.py<dir:pkg-a/b",
            "pkg/a/d/w.py<dir:pkg-a/d",
            "pkg/a/x.py<module:pkg-a",
        ]
    );
}

#[test]
fn a_chain_of_directories_with_one_child_and_no_files_is_one_container() {
    let graph = scan(
        "compaction",
        &[
            ("app/core/x/y/z/f.py", ""),
            ("app/core/p/g.py", ""),
            ("app/core/p/s/t/h.py", ""),
            ("app/core/p/k.py", ""),
        ],
    );
    assert_eq!(
        directories(&graph),
        [
            "dir:app-core/p p p<module:app-core",
            "dir:app-core/p/s/t s/t s/t<dir:app-core/p",
            "dir:app-core/x/y/z x/y/z x/y/z<module:app-core",
        ]
    );
}

#[test]
fn directories_are_relative_to_the_common_directory_of_the_module_files() {
    let graph = scan(
        "base",
        &[("lib/pyproject.toml", ""), ("lib/src/z.py", ""), ("lib/src/q.py", "")],
    );
    assert_eq!(directories(&graph), Vec::<String>::new());
    assert_eq!(
        names(&graph, "File"),
        ["lib/src/q.py<module:lib", "lib/src/z.py<module:lib"]
    );
}

#[test]
fn a_root_file_module_has_no_directories() {
    let graph = scan(
        "root",
        &[("main.py", ""), ("tools/misc/y.py", ""), ("tools/misc/deep/w.py", "")],
    );
    assert_eq!(directories(&graph), ["dir:tools-misc/deep deep deep<module:tools-misc"]);
    assert!(names(&graph, "File").contains(&"main.py<module:main".to_owned()));
}

#[test]
fn the_view_folds_to_modules_unless_told_deeper() {
    let files = [("pkg/a/b/y.py", ""), ("pkg/a/x.py", "")];
    let depth = |code: Code| read(&code, "depth", &files).view.limits.and_then(|l| l.max_depth);
    assert_eq!(depth(Code::of(&[])), Some(1));
    assert_eq!(depth(Code::of(&[]).with_depth(4)), Some(4));
    let view = serde_json::to_value(read(&Code::of(&[]), "roles", &files).view).unwrap();
    assert_eq!(view["roles"]["Directory"], "container");
    assert_eq!(view["limits"], json!({ "maxDepth": 1 }));
}

/// A projection as the viewer reads it, without what nesting alone changes: which containers are collapsed and what
/// the totals count below them.
fn flat(mut projection: Value) -> Value {
    projection["containers"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .for_each(|c| {
            c["collapsed"] = json!(false);
            c["totals"]["containers"] = json!(0);
        });
    projection
}

#[test]
fn a_projection_cut_at_depth_one_is_the_flat_module_projection() {
    let emit = read(
        &Code::of(&[]),
        "flat",
        &[
            ("pkg/a/x.py", "import pkg.b.y\n\ndef f():\n    if 1:\n        pass\n"),
            ("pkg/a/b/c/z.py", "import pkg.a.x\n"),
            ("pkg/b/y.py", ""),
            ("pkg/b/q/v.py", "import pkg.a.b.c.z\n"),
            ("main.py", "import pkg.a.x\n"),
        ],
    );
    let nested = kernel::project(&emit.graph, &emit.view, &Cut::default()).unwrap();
    let mut graph = emit.graph.clone();
    let module = |graph: &Graph, id: &str| {
        let mut at = id.to_owned();
        while let Some(parent) = graph.nodes.iter().find(|n| n.id == at).unwrap().parent.clone() {
            at = parent;
            if at.starts_with("module:") {
                break;
            }
        }
        at
    };
    let homes: Vec<(String, String)> = graph
        .nodes
        .iter()
        .filter(|n| n.label == "File")
        .map(|n| (n.id.clone(), module(&emit.graph, &n.id)))
        .collect();
    graph.nodes.retain(|n| n.label != "Directory");
    graph.nodes.iter_mut().for_each(|n| {
        if let Some((_, home)) = homes.iter().find(|(id, _)| *id == n.id) {
            n.parent = Some(home.clone());
        }
    });
    let mut view = emit.view.clone();
    view.limits = None;
    view.roles.remove("Directory");
    let plain = kernel::project(&graph, &view, &Cut::default()).unwrap();
    assert_eq!(
        flat(serde_json::to_value(nested).unwrap()),
        flat(serde_json::to_value(plain).unwrap())
    );
}

#[test]
fn a_projection_with_no_limit_lists_the_directories_that_hold_files() {
    let emit = read(
        &Code::of(&[]),
        "deep",
        &[
            ("pkg/a/x.py", ""),
            ("pkg/a/b/y.py", ""),
            ("pkg/a/b/c/z.py", "import pkg.a.x\n"),
        ],
    );
    let mut view = emit.view;
    view.limits = None;
    let deep = kernel::project(&emit.graph, &view, &Cut::default()).unwrap();
    let names = deep.containers.iter().map(|c| c.path.as_str()).collect::<Vec<_>>();
    assert_eq!(names, ["pkg/a", "pkg/a/b", "pkg/a/b/c"]);
    assert_eq!(deep.units.len(), 3);
}
