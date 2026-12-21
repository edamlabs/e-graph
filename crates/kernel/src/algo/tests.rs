//! The graph algorithms a domain calls over indices: strongly connected components, cycles, transitive reach.

use crate::algo::Digraph;

/// 0 → 1 → 2 → 0 (a cycle), 2 → 3, 3 → 4, 4 → 3 (a second cycle), 5 → 0, 6 alone.
fn graph() -> Digraph {
    Digraph::new(7, [(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 3), (5, 0)])
}

#[test]
fn cycles_are_the_components_with_more_than_one_member_sorted_by_first_member() {
    assert_eq!(graph().components().cycles(), [vec![0, 1, 2], vec![3, 4]]);
}

#[test]
fn a_chain_has_no_cycle() {
    assert_eq!(Digraph::new(3, [(0, 1), (1, 2)]).components().cycles().len(), 0);
}

#[test]
fn reach_counts_the_nodes_that_depend_on_each_node_itself_excluded() {
    let graph = graph();
    assert_eq!(graph.components().reach(&graph), [3, 3, 3, 5, 5, 0, 0]);
}

#[test]
fn degrees_count_distinct_neighbours_and_ignore_repeated_edges() {
    let graph = Digraph::new(3, [(0, 1), (0, 1), (0, 2), (1, 2)]);
    assert_eq!(
        (0..3).map(|v| (graph.fan_in(v), graph.fan_out(v))).collect::<Vec<_>>(),
        [(0, 2), (1, 1), (2, 0)]
    );
}

#[test]
fn depths_are_the_hops_from_a_source_along_the_edges_and_none_where_unreachable() {
    assert_eq!(
        graph().depths(5),
        [Some(1), Some(2), Some(3), Some(4), Some(5), Some(0), None]
    );
}

#[test]
fn heights_of_each_node_count_the_longest_chain_down_to_a_sink_and_a_cycle_shares_one() {
    assert_eq!(graph().components().heights(&graph()), [1, 1, 1, 0, 0, 2, 0]);
}

#[test]
fn a_component_names_each_node_group() {
    let components = graph().components();
    assert_eq!(components.of[0], components.of[2]);
    assert_ne!(components.of[0], components.of[3]);
    assert_eq!(components.members[components.of[3]], [3, 4]);
}

#[test]
fn back_edges_close_each_loop_on_a_search_from_the_sources_first() {
    assert_eq!(graph().back_edges(), [(2, 0), (4, 3)]);
}

#[test]
fn back_edges_start_at_a_source_before_a_smaller_index_inside_the_loop() {
    assert_eq!(Digraph::new(3, [(0, 1), (1, 0), (2, 1)]).back_edges(), [(0, 1)]);
}

#[test]
fn back_edges_of_a_loop_with_no_source_start_at_its_smallest_index() {
    assert_eq!(Digraph::new(3, [(0, 1), (1, 2), (2, 0)]).back_edges(), [(2, 0)]);
}
