//! Properties over random graphs, with and without cycles: one trunk, a forest, ranks rising, cycle members sharing

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed read, parse or projection is the test failing"
)]
//! a layer, link weights accounted for, and output independent of input order.

use std::collections::BTreeMap;

use egraph_core::model::annotation::Annotations;
use egraph_core::model::graph::{Edge, Graph, Node};
use egraph_core::model::projection::Projection;
use egraph_core::model::view::{self, Cut, Metrics, Role, View};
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
                label: "r".into(),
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

fn project(graph: &Graph) -> Projection {
    egraph_core::project(graph, &view(), &Cut::default()).unwrap()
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
        let accounted = p.stats.inside_links.0 + p.stats.branch_links.0 + p.stats.thread_links.0;
        prop_assert!((total - accounted).abs() < 1e-9);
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
