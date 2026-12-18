//! The five questions and the in-process answer every driver is checked against, on the typed fixture.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_naming::NamingError;
use egraph_naming::retrieve::{Answer, Direction, Hops, Path as Route, Reference, Retrieve, Shape};

fn typed() -> Graph {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/drivers/typed.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn ids(values: &[&str]) -> Answer {
    Answer::Ids(values.iter().map(|id| (*id).to_owned()).collect())
}

fn pairs(values: &[(&str, &str)]) -> Answer {
    Answer::Pairs(values.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect())
}

fn route(values: &[&str]) -> Answer {
    Answer::Path(Some(
        Route::new(values.iter().map(|id| (*id).to_owned()).collect()).unwrap(),
    ))
}

fn neighbours(id: &str, direction: Direction, kind: Option<&str>) -> Retrieve {
    Retrieve::Neighbours {
        id: id.to_owned(),
        direction,
        kind: kind.map(str::to_owned),
    }
}

fn pattern(from: &str, kind: &str, to: &str, name: Option<&str>) -> Retrieve {
    Retrieve::Pattern {
        from: from.to_owned(),
        kind: kind.to_owned(),
        to: to.to_owned(),
        name: name.map(str::to_owned),
    }
}

fn path(from: &str, to: &str) -> Retrieve {
    Retrieve::Path {
        from: from.to_owned(),
        to: to.to_owned(),
    }
}

fn subgraph(id: &str, hops: u8, direction: Direction) -> Retrieve {
    Retrieve::Subgraph {
        id: id.to_owned(),
        hops: Hops::new(hops).unwrap(),
        direction,
    }
}

fn lookup(id: &str) -> Retrieve {
    Retrieve::Lookup { id: id.to_owned() }
}

#[test]
fn retrieve_lookup_returns_the_node_with_its_properties() {
    let graph = typed();
    let Answer::Node(Some(node)) = Reference::of(&graph).answer(&lookup("a/ü.rs")) else {
        panic!("a node");
    };
    assert_eq!((node.label.as_str(), node.name.as_str()), ("File", "line\nbreak.rs"));
    assert_eq!(node.props, graph.nodes[2].props);
}

#[test]
fn retrieve_lookup_of_an_absent_id_is_none() {
    assert_eq!(Reference::of(&typed()).answer(&lookup("nope")), Answer::Node(None));
}

#[test]
fn retrieve_neighbours_follow_direction_and_kind() {
    let graph = typed();
    let oracle = Reference::of(&graph);
    let cases = [
        (neighbours("m2", Direction::Out, None), ids(&["m1"])),
        (neighbours("m2", Direction::In, None), ids(&["m1", "a/ü.rs"])),
        (neighbours("m2", Direction::Both, None), ids(&["m1", "a/ü.rs"])),
        (neighbours("f1", Direction::Out, Some("calls")), ids(&["f2"])),
        (neighbours("f1", Direction::Out, Some("defined in")), ids(&["d1"])),
        (neighbours("f1", Direction::Both, None), ids(&["f2", "d1"])),
        (neighbours("f1", Direction::In, Some("imports")), ids(&[])),
        (neighbours("nope", Direction::Both, None), ids(&[])),
    ];
    for (request, expected) in cases {
        assert_eq!(oracle.answer(&request), expected, "{request:?}");
    }
}

#[test]
fn retrieve_pattern_links_labels_through_a_type_and_filters_on_the_name() {
    let graph = typed();
    let oracle = Reference::of(&graph);
    let cases = [
        (
            pattern("File", "imports", "Module", Some("util")),
            pairs(&[("a/ü.rs", "m2")]),
        ),
        (
            pattern("Function", "calls", "Function", None),
            pairs(&[("f1", "f2"), ("f2", "f1")]),
        ),
        (
            pattern("Function", "calls", "Function", Some("")),
            pairs(&[("f1", "f2")]),
        ),
        (
            pattern("Function", "calls", "Function", Some("one")),
            pairs(&[("f2", "f1")]),
        ),
        (pattern("File", "calls", "Module", None), pairs(&[])),
    ];
    for (request, expected) in cases {
        assert_eq!(oracle.answer(&request), expected, "{request:?}");
    }
}

#[test]
fn retrieve_path_is_the_shortest_by_hops_or_none() {
    let graph = typed();
    let oracle = Reference::of(&graph);
    let cases = [
        (path("f1", "b.rs"), route(&["f1", "d1", "b.rs"])),
        (path("f2", "b.rs"), route(&["f2", "f1", "d1", "b.rs"])),
        (path("m1", "m1"), route(&["m1"])),
        (path("b.rs", "f1"), Answer::Path(None)),
        (path("f1", "nope"), Answer::Path(None)),
    ];
    for (request, expected) in cases {
        assert_eq!(oracle.answer(&request), expected, "{request:?}");
    }
}

#[test]
fn retrieve_path_length_counts_hops() {
    assert_eq!(
        Route::new(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
            .unwrap()
            .length(),
        2
    );
    assert_eq!(Route::new(Vec::new()), None);
}

#[test]
fn retrieve_subgraph_is_the_induced_graph_within_the_hops() {
    let graph = typed();
    let oracle = Reference::of(&graph);
    let nodes_of = |request: &Retrieve| -> BTreeSet<String> {
        let Answer::Subgraph(found) = oracle.answer(request) else {
            panic!("a subgraph");
        };
        found.nodes.iter().map(|node| node.id.clone()).collect()
    };
    let edges_of = |request: &Retrieve| -> usize {
        let Answer::Subgraph(found) = oracle.answer(request) else {
            panic!("a subgraph");
        };
        found.edges.len()
    };
    let near = subgraph("f1", 1, Direction::Both);
    assert_eq!(nodes_of(&near), ["d1", "f1", "f2"].map(str::to_owned).into());
    assert_eq!(edges_of(&near), 4);
    let farther = subgraph("f1", 2, Direction::Both);
    assert_eq!(nodes_of(&farther), ["b.rs", "d1", "f1", "f2"].map(str::to_owned).into());
    assert_eq!(edges_of(&farther), 5);
    assert_eq!(
        nodes_of(&subgraph("b.rs", 3, Direction::Out)),
        ["b.rs"].map(str::to_owned).into()
    );
    assert_eq!(nodes_of(&subgraph("nope", 1, Direction::Both)), BTreeSet::new());
}

#[test]
fn retrieve_hops_stop_at_three() {
    assert_eq!(Hops::new(3).unwrap().get(), 3);
    assert_eq!(Hops::new(4), Err(NamingError::Hops(4)));
    assert_eq!(Hops::new(0), Err(NamingError::Hops(0)));
}

#[test]
fn retrieve_a_route_the_graph_does_not_have_disagrees() {
    let graph = typed();
    let oracle = Reference::of(&graph);
    let request = path("f1", "b.rs");
    assert!(oracle.agrees(&request, &route(&["f1", "d1", "b.rs"])));
    assert!(!oracle.agrees(&request, &route(&["f1", "b.rs"])));
    assert!(!oracle.agrees(&request, &route(&["f1", "f2", "f1", "d1", "b.rs"])));
    assert!(!oracle.agrees(&request, &Answer::Path(None)));
}

#[test]
fn retrieve_sampling_is_seeded_and_covers_every_shape() {
    let graph = typed();
    let oracle = Reference::of(&graph);
    for shape in Shape::ALL {
        let first = oracle.sample(7, shape, 20);
        assert_eq!(first, oracle.sample(7, shape, 20), "{shape}");
        assert_eq!(first.len(), 20);
        assert!(first.iter().all(|request| request.shape() == shape));
        assert_ne!(first, oracle.sample(8, shape, 20), "{shape}");
    }
}
