//! The cut: depth folding, budgets, aggregation, explicit lists, and totals that never move.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failed parse or projection is the test failing"
)]

use std::collections::BTreeMap;

use crate::error::Code;
use crate::model::annotation::Annotations;
use crate::model::graph::{Graph, Node};
use crate::model::projection::{Container, Projection};
use crate::model::view::{Cut, View};
use proptest::prelude::*;
use serde_json::{Value, json};

/// R{A{A1{A11}}, B}, S: containers; units a1 a2 | x1 x2 x3 | y1 | b1 | s1; element e1 under x1.
fn nested() -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": [
            { "id": "R", "label": "C", "name": "r" },
            { "id": "A", "label": "C", "name": "a", "parent": "R" },
            { "id": "A1", "label": "C", "name": "a1", "parent": "A" },
            { "id": "A11", "label": "C", "name": "a11", "parent": "A1" },
            { "id": "B", "label": "C", "name": "b", "parent": "R" },
            { "id": "S", "label": "C", "name": "s" },
            { "id": "a1", "label": "U", "name": "a1", "parent": "A", "metrics": { "size": 1 } },
            { "id": "a2", "label": "U", "name": "a2", "parent": "A", "metrics": { "size": 2 } },
            { "id": "x1", "label": "U", "name": "x1", "parent": "A1", "metrics": { "size": 10 } },
            { "id": "x2", "label": "U", "name": "x2", "parent": "A1", "metrics": { "size": 20 } },
            { "id": "x3", "label": "U", "name": "x3", "parent": "A1", "metrics": { "size": 30 } },
            { "id": "y1", "label": "U", "name": "y1", "parent": "A11", "metrics": { "size": 100 } },
            { "id": "b1", "label": "U", "name": "b1", "parent": "B", "metrics": { "size": 5 } },
            { "id": "s1", "label": "U", "name": "s1", "parent": "S", "metrics": { "size": 7 } },
            { "id": "e1", "label": "E", "name": "e1", "parent": "x1" }
        ],
        "edges": [
            { "from": "x1", "to": "b1", "label": "r" },
            { "from": "y1", "to": "s1", "label": "r" },
            { "from": "b1", "to": "s1", "label": "r" }
        ],
        "signals": [
            { "id": "w", "kind": "k", "severity": "warning", "nodes": ["y1", "e1"] }
        ]
    }))
    .unwrap()
}

fn view(strategy: &Value, limits: &Value) -> View {
    serde_json::from_value(json!({
        "schema": "view/0.1",
        "roles": { "C": "container", "U": "unit", "E": "element" },
        "strategy": strategy,
        "metrics": { "unitSize": "size" },
        "limits": limits
    }))
    .unwrap()
}

fn containment(limits: &Value) -> View {
    view(&json!({ "type": "containment" }), limits)
}

fn cut(expanded: &[&str], collapsed: &[&str]) -> Cut {
    Cut {
        expanded: expanded.iter().map(|&s| s.to_owned()).collect(),
        collapsed: collapsed.iter().map(|&s| s.to_owned()).collect(),
    }
}

fn run(view: &View, cut: &Cut) -> Projection {
    crate::project(&nested(), view, cut).unwrap()
}

fn ids(p: &Projection) -> Vec<&str> {
    p.containers.iter().map(|c| c.id.as_str()).collect()
}

fn container<'a>(p: &'a Projection, id: &str) -> &'a Container {
    p.containers.iter().find(|c| c.id == id).unwrap()
}

fn unit_ids_of<'a>(p: &'a Projection, id: &str) -> Vec<&'a str> {
    let at = p.containers.iter().position(|c| c.id == id).unwrap();
    p.units
        .iter()
        .filter(|u| u.container == at)
        .map(|u| u.id.as_str())
        .collect()
}

#[test]
fn depth_folds_into_nearest_visible_ancestor() {
    let p = run(&containment(&json!({ "maxDepth": 2 })), &Cut::default());
    assert_eq!(ids(&p), ["R", "A", "B", "S"]);
    assert!(container(&p, "A").collapsed);
    assert!(!container(&p, "B").collapsed);
    assert_eq!(unit_ids_of(&p, "A"), ["a1", "a2", "x1", "x2", "x3", "y1"]);
    assert_eq!(p.elements.len(), 1, "the element follows its unit");
}

#[test]
fn depth_one_leaves_roots() {
    let p = run(&containment(&json!({ "maxDepth": 1 })), &Cut::default());
    assert_eq!(ids(&p), ["R", "S"]);
    assert!(container(&p, "R").collapsed);
    assert_eq!(unit_ids_of(&p, "R").len(), 7);
    let to_s: Vec<_> = p.links.iter().map(|l| (l.from, l.to)).collect();
    assert!(!to_s.is_empty(), "links lift onto the visible units");
}

#[test]
fn depth_zero_clamps_to_one() {
    let p = run(&containment(&json!({ "maxDepth": 0 })), &Cut::default());
    assert_eq!(ids(&p), ["R", "S"]);
}

#[test]
fn container_budget_steps_depth_down() {
    let limits = |budget: u32| json!({ "maxDepth": 4, "containerBudget": budget });
    assert_eq!(run(&containment(&limits(6)), &Cut::default()).containers.len(), 6);
    assert_eq!(run(&containment(&limits(5)), &Cut::default()).containers.len(), 5);
    assert_eq!(run(&containment(&limits(4)), &Cut::default()).containers.len(), 4);
    assert_eq!(
        run(&containment(&limits(1)), &Cut::default()).containers.len(),
        2,
        "floor is depth 1"
    );
}

#[test]
fn container_budget_without_max_depth_starts_from_the_deepest() {
    let p = run(&containment(&json!({ "containerBudget": 4 })), &Cut::default());
    assert_eq!(p.containers.len(), 4);
}

#[test]
fn unit_budget_aggregates_the_fullest_containers_first() {
    let p = run(&containment(&json!({ "unitBudget": 5 })), &Cut::default());
    assert_eq!(p.units.len(), 5);
    let aggregated: Vec<_> = p.units.iter().filter(|u| u.aggregated).collect();
    assert_eq!(aggregated.len(), 2);
    let of = |id: &str| {
        let at = p.containers.iter().position(|c| c.id == id).unwrap();
        aggregated.iter().find(|u| u.container == at).unwrap()
    };
    assert_eq!((of("A1").size.0, of("A").size.0), (60.0, 3.0));
    assert_eq!(container(&p, "A1").totals.units, 4, "totals keep the real figures");
    assert_eq!(p.elements.len(), 0, "an aggregated unit has no elements");
    let sizes: f64 = p.units.iter().map(|u| u.size.0).sum();
    assert_eq!(sizes, 1.0 + 2.0 + 10.0 + 20.0 + 30.0 + 100.0 + 5.0 + 7.0);
    let a1 = p
        .units
        .iter()
        .position(|u| u.aggregated && u.container == p.containers.iter().position(|c| c.id == "A1").unwrap());
    assert!(
        p.links.iter().any(|l| Some(l.from) == a1),
        "links lift onto the aggregated unit"
    );
    assert!(
        p.signals[0].elements.is_empty(),
        "a signal on a dropped element loses it"
    );
}

#[test]
fn unit_budget_emits_no_self_link_for_an_edge_inside_an_aggregate() {
    let mut graph = nested();
    graph
        .edges
        .push(serde_json::from_value(json!({ "from": "x1", "to": "x2", "label": "r" })).unwrap());
    let p = crate::project(&graph, &containment(&json!({ "unitBudget": 5 })), &Cut::default()).unwrap();
    assert!(p.units.iter().any(|u| u.aggregated));
    assert!(p.links.iter().all(|l| l.from != l.to));
    let s = &p.stats;
    let split = s.inside_links.0 + s.branch_links.0 + s.thread_links.0 + s.other_links.0;
    let drawn: f64 = p.links.iter().map(|l| l.weight.0).sum();
    assert!((split - drawn).abs() < 1e-9, "stats {split} vs links {drawn}");
}

#[test]
fn dependency_layers_lists_a_container_that_only_groups_others() {
    let layers = view(&json!({ "type": "dependency-layers", "relations": ["r"] }), &json!({}));
    let p = run(&layers, &Cut::default());
    assert_eq!(ids(&p), ["R", "A", "A1", "A11", "B", "S"]);
}

#[test]
fn unit_budget_none_aggregates_nothing() {
    let p = run(&containment(&json!({})), &Cut::default());
    assert!(p.units.iter().all(|u| !u.aggregated));
    assert_eq!(p.units.len(), 8);
}

#[test]
fn folding_leaves_totals_unchanged() {
    let whole = run(&containment(&json!({})), &Cut::default());
    let cut_down = run(
        &containment(&json!({ "maxDepth": 1, "unitBudget": 3 })),
        &Cut::default(),
    );
    cut_down.containers.iter().for_each(|c| {
        assert_eq!(c.totals, container(&whole, &c.id).totals, "totals of {}", c.id);
    });
}

#[test]
fn dependency_layers_list_only_visible_containers_with_units() {
    let layers = view(
        &json!({ "type": "dependency-layers", "relations": ["r"] }),
        &json!({ "maxDepth": 1 }),
    );
    let p = run(&layers, &Cut::default());
    assert_eq!(ids(&p), ["R", "S"], "R owns the units folded into it");
    assert!(container(&p, "R").collapsed);
}

#[test]
fn expanded_opens_below_the_depth() {
    let p = run(&containment(&json!({ "maxDepth": 1 })), &cut(&["R", "A"], &[]));
    assert_eq!(ids(&p), ["R", "A", "A1", "B", "S"]);
    assert!(container(&p, "A1").collapsed, "A11 still folded: A1 is not expanded");
}

#[test]
fn expanded_below_a_closed_ancestor_stays_folded() {
    let p = run(&containment(&json!({ "maxDepth": 1 })), &cut(&["A"], &[]));
    assert_eq!(ids(&p), ["R", "S"]);
}

#[test]
fn collapsed_folds_above_the_depth() {
    let p = run(&containment(&json!({})), &cut(&[], &["A"]));
    assert_eq!(ids(&p), ["R", "A", "B", "S"]);
    assert!(container(&p, "A").collapsed);
}

#[test]
fn collapsed_beats_expanded() {
    let p = run(&containment(&json!({})), &cut(&["A"], &["A"]));
    assert_eq!(ids(&p), ["R", "A", "B", "S"]);
}

#[test]
fn explicit_lists_hold_against_the_container_budget() {
    let p = run(
        &containment(&json!({ "maxDepth": 4, "containerBudget": 4 })),
        &cut(&["R", "A"], &[]),
    );
    assert_eq!(
        p.containers.len(),
        5,
        "R, A, A1, B, S: R and A stay open while the depth steps down to 1"
    );
}

#[test]
fn unknown_cut_ids_fail_typed() {
    for bad in [cut(&["nope"], &[]), cut(&[], &["nope"]), cut(&["a1"], &[])] {
        let error = crate::project(&nested(), &containment(&json!({})), &bad).unwrap_err();
        assert_eq!(error.code, Code::UnknownCutNode);
    }
}

fn random_graph(shape: &[(u8, u8)]) -> Graph {
    let mut nodes: Vec<Node> = Vec::new();
    let node = |id: String, label: &str, parent: Option<String>, size: f64| Node {
        id,
        label: label.into(),
        name: "n".into(),
        parent,
        metrics: [("size".to_owned(), size)].into(),
        props: None,
        source: None,
        traits: BTreeMap::default(),
    };
    shape.iter().enumerate().for_each(|(i, &(up, units))| {
        let parent = (i > 0 && up % 4 != 0).then(|| format!("c{}", usize::from(up) % i));
        nodes.push(node(format!("c{i}"), "C", parent, 0.0));
        (0..units % 5).for_each(|k| {
            nodes.push(node(format!("u{i}-{k}"), "U", Some(format!("c{i}")), f64::from(k + 1)));
            nodes.push(node(format!("e{i}-{k}"), "E", Some(format!("u{i}-{k}")), 1.0));
        });
    });
    Graph {
        schema: "graph/0.1".into(),
        domain: None,
        title: None,
        nodes,
        edges: Vec::new(),
        signals: Vec::new(),
        intrinsics: None,
        namespaces: Vec::new(),
        annotations: Annotations::default(),
        annotation_errors: Vec::new(),
    }
}

proptest! {
    #[test]
    fn folding_never_changes_the_sum_of_totals(
        shape in prop::collection::vec((any::<u8>(), any::<u8>()), 1..24),
        depth in prop::option::of(0_u32..5),
        containers in prop::option::of(0_u32..8),
        units in prop::option::of(0_u32..12),
        picks in prop::collection::vec((any::<prop::sample::Index>(), any::<bool>()), 0..4),
    ) {
        let graph = random_graph(&shape);
        let all: Vec<String> = (0..shape.len()).map(|i| format!("c{i}")).collect();
        let named = |wanted: bool| -> Vec<String> {
            picks.iter().filter(|(_, open)| *open == wanted).map(|(at, _)| all[at.index(all.len())].clone()).collect()
        };
        let chosen = Cut { expanded: named(true), collapsed: named(false) };
        let view = containment(&json!({ "maxDepth": depth, "containerBudget": containers, "unitBudget": units }));
        let whole = crate::project(&graph, &containment(&json!({})), &Cut::default()).unwrap();
        let folded = crate::project(&graph, &view, &chosen).unwrap();
        let sum = |p: &Projection| {
            p.containers
                .iter()
                .filter(|c| c.containment_parent.0.is_none())
                .fold((0, 0, 0, 0.0), |acc, c| {
                    (acc.0 + c.totals.containers, acc.1 + c.totals.units, acc.2 + c.totals.elements, acc.3 + c.totals.size.0)
                })
        };
        prop_assert_eq!(sum(&folded), sum(&whole));
        let unit_size = |p: &Projection| p.units.iter().map(|u| u.size.0).sum::<f64>();
        prop_assert!((unit_size(&folded) - unit_size(&whole)).abs() < 1e-9);
    }
}
