//! Properties over random graphs, with and without cycles: one trunk, a forest, ranks rising, cycle members sharing

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]
//! a layer, link weights accounted for, and output independent of input order.

use std::collections::BTreeMap;

use crate::model::annotation::Annotations;
use crate::model::graph::{Edge, Graph, Node};
use crate::model::projection::Projection;
use crate::model::view::{self, Cut, Metrics, Role, View};
use proptest::prelude::*;

fn view() -> View {
    View {
        annotations: None,
        schema: "view/0.1".into(),
        roles: [("C".to_owned(), Role::Container), ("U".to_owned(), Role::Unit)].into(),
        strategy: view::Strategy::DependencyLayers {
            tiebreak: None,
            relations: vec!["r".into()],
            emit_cycle_signals: false,
        },
        metrics: Metrics {
            unit_size: Some("size".into()),
            ..Metrics::default()
        },
        limits: None,
        theme: None,
    }
}

/// `containers` containers, each with 1..=3 units, and unit edges `(from, to, weight)`.
fn graph(containers: usize, sizes: &[u8], edges: &[(usize, usize, u8)]) -> Graph {
    let units: Vec<(usize, usize)> = (0..containers)
        .flat_map(|c| (0..=usize::from(sizes[c] % 3)).map(move |k| (c, k)))
        .collect();
    let mut nodes: Vec<Node> = (0..containers)
        .map(|c| Node {
            id: format!("c{c}"),
            label: "C".into(),
            name: format!("n{}", c % 4),
            parent: None,
            metrics: BTreeMap::default(),
            props: None,
            source: None,
            traits: BTreeMap::default(),
        })
        .collect();
    nodes.extend(units.iter().map(|&(c, k)| Node {
        id: format!("u{c}-{k}"),
        label: "U".into(),
        name: format!("f{k}"),
        parent: Some(format!("c{c}")),
        metrics: [("size".to_owned(), f64::from(sizes[c]))].into(),
        props: None,
        source: None,
        traits: BTreeMap::default(),
    }));
    let edges = edges
        .iter()
        .map(|&(a, b, w)| {
            let (ua, ub) = (units[a % units.len()], units[b % units.len()]);
            Edge {
                from: format!("u{}-{}", ua.0, ua.1),
                to: format!("u{}-{}", ub.0, ub.1),
                label: if w % 2 == 0 { "r" } else { "other" }.into(),
                weight: f64::from(w % 3 + 1),
                props: None,
            }
        })
        .collect();
    Graph {
        schema: "graph/0.1".into(),
        domain: None,
        title: None,
        nodes,
        edges,
        signals: Vec::new(),
        intrinsics: None,
        namespaces: Vec::new(),
        annotations: Annotations::default(),
        annotation_errors: Vec::new(),
    }
}

/// The four terms of the link split: inside, branch, thread and other.
fn split(p: &Projection) -> f64 {
    let s = &p.stats;
    s.inside_links.0 + s.branch_links.0 + s.thread_links.0 + s.other_links.0
}

fn project(graph: &Graph) -> Projection {
    crate::project(graph, &view(), &Cut::default()).unwrap()
}

/// Container count, sizes, unit edges and a shuffle seed.
type Case = (usize, Vec<u8>, Vec<(usize, usize, u8)>, u64);

fn case() -> impl Strategy<Value = Case> {
    (1usize..24).prop_flat_map(|n| {
        (
            Just(n),
            prop::collection::vec(any::<u8>(), n),
            prop::collection::vec((0usize..200, 0usize..200, any::<u8>()), 0..80),
            any::<u64>(),
        )
    })
}

proptest! {
    #[test]
    fn structure_holds((n, sizes, edges, _seed) in case()) {
        let p = project(&graph(n, &sizes, &edges));
        let c = &p.containers;
        prop_assert_eq!(c.iter().filter(|x| x.trunk).count(), 1);
        for (i, x) in c.iter().enumerate() {
            let parent = x.tree_parent.0;
            prop_assert!(parent != Some(i));
            if let Some(p) = parent {
                prop_assert!(x.rank > c[p].rank);
                prop_assert_eq!(x.root, c[p].root);
            } else {
                prop_assert_eq!(x.root, i);
                prop_assert_eq!(x.rank, 0);
            }
            for y in c.iter().filter(|y| y.component == x.component) {
                prop_assert_eq!(y.layer, x.layer);
            }
        }
        let total: f64 = p.links.iter().map(|l| l.weight.0).sum();
        prop_assert!((total - split(&p)).abs() < 1e-9);
    }

    #[test]
    fn input_order_does_not_matter((n, sizes, edges, seed) in case()) {
        let g = graph(n, &sizes, &edges);
        let mut shuffled = g.clone();
        let rotate = |len: usize| if len == 0 { 0 } else { usize::try_from(seed % len as u64).unwrap() };
        let (nodes, links) = (rotate(shuffled.nodes.len()), rotate(shuffled.edges.len()));
        shuffled.nodes.rotate_left(nodes);
        shuffled.nodes.reverse();
        shuffled.edges.rotate_left(links);
        shuffled.edges.reverse();
        prop_assert_eq!(serde_json::to_string(&project(&g)).unwrap(), serde_json::to_string(&project(&shuffled)).unwrap());
    }
}

/// Two containers, one unit each, and the given edges over `c0 c1 u0 u1`; the view orders by `r` only.
fn two(edges: &serde_json::Value) -> Projection {
    let graph: Graph = serde_json::from_value(serde_json::json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "c0", "label": "C", "name": "c0" },
            { "id": "c1", "label": "C", "name": "c1" },
            { "id": "u0", "label": "U", "name": "u0", "parent": "c0", "metrics": { "size": 1 } },
            { "id": "u1", "label": "U", "name": "u1", "parent": "c1", "metrics": { "size": 1 } }
        ],
        "edges": edges
    }))
    .unwrap();
    project(&graph)
}

#[test]
fn split_counts_a_link_outside_the_ordering_relations_as_other() {
    let p = two(&serde_json::json!([
        { "from": "u0", "to": "u1", "label": "r", "weight": 2 },
        { "from": "u0", "to": "u1", "label": "uses", "weight": 3 }
    ]));
    assert_eq!(p.links.len(), 2);
    assert_eq!(p.stats.other_links.0, 3.0);
    assert_eq!(p.stats.branch_links.0 + p.stats.thread_links.0, 2.0);
    assert!((split(&p) - 5.0).abs() < 1e-9);
}

#[test]
fn split_leaves_a_container_ended_edge_out_of_branch_and_thread() {
    let p = two(&serde_json::json!([
        { "from": "u0", "to": "u1", "label": "r", "weight": 2 },
        { "from": "c0", "to": "c1", "label": "r", "weight": 5 }
    ]));
    assert_eq!(p.links.len(), 1, "a container end yields no link");
    assert_eq!(p.stats.branch_links.0 + p.stats.thread_links.0, 2.0);
    assert!((split(&p) - p.links.iter().map(|l| l.weight.0).sum::<f64>()).abs() < 1e-9);
}
