//! A toy domain for the engine's tests: `.txt` files under one root container, consecutive files related.

#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    dead_code,
    reason = "shared by several test crates, each using part; a failed write is the test failing"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use egraph_core::model::annotation::Annotations;
use egraph_core::model::graph::{Edge, Graph, Node};
use egraph_core::model::view::View;
use egraph_engine::annotator::Registry;
use egraph_engine::{Domain, Emit, Harvest, Source, Want};
use serde_json::json;

pub struct Toy;

impl Domain for Toy {
    type Facts = usize;

    fn enters(&self, _dir: &str) -> bool {
        true
    }

    fn wants(&self, path: &str) -> Want {
        if Path::new(path).extension().is_some_and(|e| e == "txt") {
            Want::Parse
        } else {
            Want::Skip
        }
    }

    fn parse(&self, source: &Source) -> usize {
        source.text.lines().count()
    }

    fn emit(&self, harvest: Harvest<usize>) -> Emit {
        let node = |id: String, label: &str, name: String, parent: Option<&str>, uri: Option<&str>| Node {
            id,
            label: label.into(),
            name,
            parent: parent.map(Into::into),
            metrics: BTreeMap::new(),
            props: None,
            source: uri.map(|u| json!({ "uri": u })),
            traits: BTreeMap::new(),
        };
        let mut nodes = vec![node("root".into(), "C", harvest.title.clone(), None, None)];
        let mut edges = Vec::new();
        for (source, lines) in &harvest.parsed {
            let id = format!("file:{}", source.path);
            nodes.push(node(
                id.clone(),
                "U",
                source.path.clone(),
                Some("root"),
                Some(&source.path),
            ));
            nodes.last_mut().unwrap().metrics.insert("loc".into(), *lines as f64);
        }
        let ids: Vec<String> = nodes.iter().skip(1).map(|n| n.id.clone()).collect();
        for pair in ids.windows(2) {
            edges.push(Edge {
                from: pair[0].clone(),
                to: pair[1].clone(),
                label: "imports".into(),
                weight: 1.0,
                props: None,
            });
        }
        let graph = Graph {
            schema: "graph/0.1".into(),
            domain: None,
            title: Some(harvest.title),
            nodes,
            edges,
            signals: vec![],
            intrinsics: None,
            namespaces: vec![],
            annotations: Annotations::default(),
            annotation_errors: vec![],
        };
        let view: View = serde_json::from_value(json!({
            "schema": "view/0.1",
            "roles": { "C": "container", "U": "unit" },
            "strategy": { "type": "containment" }
        }))
        .unwrap();
        Emit { graph, view }
    }
}

pub fn tree(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("egraph-engine-{name}-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    for (path, text) in [("a.txt", "one\ntwo\n"), ("b.txt", "x\n"), ("c.txt", "p\nq\nr\n")] {
        fs::write(root.join(path), text).unwrap();
    }
    root
}

pub fn scan(name: &str, registry: &Registry) -> Graph {
    let root = tree(name);
    let emit = egraph_engine::run_with(&Toy, &root, registry).unwrap();
    fs::remove_dir_all(&root).unwrap();
    egraph_core::validate(&emit.graph, &emit.view).unwrap();
    emit.graph
}
