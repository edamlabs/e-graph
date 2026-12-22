//! The graph algorithms over indices, by category, and the names they share with the bench.

use crate::algo::centrality::pagerank;
use crate::algo::clustering::lcc;
use crate::algo::community::{TOLERANCE, cdlp, louvain, louvain_within, modularity};
use crate::algo::components::{scc, wcc};
use crate::algo::layers::heights;
use crate::algo::paths::sssp;
use crate::algo::traversal::{back_edges, depths, reach};
use crate::algo::{Algorithm, Category, Digraph};

/// 0 → 1 → 2 → 0 (a cycle), 2 → 3, 3 → 4, 4 → 3 (a second cycle), 5 → 0, 6 alone.
fn graph() -> Digraph {
    Digraph::new(7, [(0, 1), (1, 2), (2, 0), (2, 3), (3, 4), (4, 3), (5, 0)])
}

#[test]
fn cycles_are_the_components_with_more_than_one_member_sorted_by_first_member() {
    assert_eq!(scc(&graph()).cycles(), [vec![0, 1, 2], vec![3, 4]]);
}

#[test]
fn a_chain_has_no_cycle() {
    assert_eq!(scc(&Digraph::new(3, [(0, 1), (1, 2)])).cycles().len(), 0);
}

#[test]
fn reach_counts_the_nodes_that_depend_on_each_node_itself_excluded() {
    let graph = graph();
    assert_eq!(reach(&graph, &scc(&graph)), [3, 3, 3, 5, 5, 0, 0]);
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
        depths(&graph(), 5),
        [Some(1), Some(2), Some(3), Some(4), Some(5), Some(0), None]
    );
}

#[test]
fn heights_of_each_node_count_the_longest_chain_down_to_a_sink_and_a_cycle_shares_one() {
    assert_eq!(heights(&graph(), &scc(&graph())), [1, 1, 1, 0, 0, 2, 0]);
}

#[test]
fn a_component_names_each_node_group() {
    let components = scc(&graph());
    assert_eq!(components.of[0], components.of[2]);
    assert_ne!(components.of[0], components.of[3]);
    assert_eq!(components.members[components.of[3]], [3, 4]);
}

#[test]
fn back_edges_close_each_loop_on_a_search_from_the_sources_first() {
    assert_eq!(back_edges(&graph()), [(2, 0), (4, 3)]);
}

#[test]
fn back_edges_start_at_a_source_before_a_smaller_index_inside_the_loop() {
    assert_eq!(back_edges(&Digraph::new(3, [(0, 1), (1, 0), (2, 1)])), [(0, 1)]);
}

#[test]
fn back_edges_of_a_loop_with_no_source_start_at_its_smallest_index() {
    assert_eq!(back_edges(&Digraph::new(3, [(0, 1), (1, 2), (2, 0)])), [(2, 0)]);
}

#[test]
fn an_algorithm_reads_back_from_its_name_and_hangs_from_one_category() {
    for algorithm in Algorithm::ALL {
        assert_eq!(algorithm.name().parse::<Algorithm>(), Ok(algorithm));
        assert!(Category::ALL.contains(&algorithm.category()));
    }
    assert!("dijkstra".parse::<Algorithm>().is_err());
}

/// Relative closeness, as the bench's epsilon rule reads it.
fn close(got: &[f64], want: &[f64]) -> bool {
    got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| (g - w).abs() <= 1e-12 * w.abs().max(1.0))
}

#[test]
fn wcc_labels_each_weak_component_by_its_smallest_node_and_walks_edges_backwards() {
    assert_eq!(wcc(&graph()), [0, 0, 0, 0, 0, 0, 6]);
    assert_eq!(wcc(&Digraph::new(3, [(2, 1)])), [0, 1, 1]);
}

#[test]
fn pagerank_spreads_a_sink_rank_over_every_node_for_a_fixed_number_of_rounds() {
    assert!(close(&pagerank(&Digraph::new(2, [(0, 1)]), 0.85, 1), &[0.2875, 0.7125]));
    let total: f64 = pagerank(&graph(), 0.85, 20).iter().sum();
    assert!((total - 1.0).abs() < 1e-12, "{total}");
    assert_eq!(pagerank(&Digraph::new(0, []), 0.85, 3), Vec::<f64>::new());
}

#[test]
fn cdlp_takes_the_most_frequent_label_both_ways_smallest_on_a_tie_synchronously() {
    let path = Digraph::new(4, [(0, 1), (1, 2)]);
    assert_eq!(cdlp(&path, 1), [1, 0, 1, 3]);
    assert_eq!(cdlp(&path, 2), [0, 1, 0, 3]);
}

#[test]
fn cdlp_counts_twice_a_neighbour_reached_both_ways() {
    assert_eq!(cdlp(&Digraph::new(3, [(0, 1), (1, 0), (0, 2)]), 1), [1, 0, 0]);
}

#[test]
fn lcc_counts_directed_links_among_the_undirected_neighbourhood() {
    let mirrored = Digraph::new(4, [(0, 1), (1, 0), (1, 2), (2, 1), (0, 2), (2, 0), (2, 3), (3, 2)]);
    assert!(close(&lcc(&mirrored), &[1.0, 1.0, 1.0 / 3.0, 0.0]));
    assert!(close(
        &lcc(&Digraph::new(3, [(0, 1), (0, 2), (1, 2)])),
        &[0.5, 0.5, 0.5]
    ));
}

#[test]
fn sssp_sums_weights_along_the_lightest_path_and_never_reaches_the_unlinked() {
    let graph = Digraph::weighted(4, [(0, 1, 4.0), (0, 2, 1.0), (2, 1, 2.0)]);
    assert_eq!(sssp(&graph, 0), [0.0, 3.0, 1.0, f64::INFINITY]);
}

/// Two four-cliques joined by one edge, both ways, and a node alone.
fn barbell() -> Digraph {
    let clique =
        |base: usize| (0..4).flat_map(move |a| (0..4).filter(move |&b| b != a).map(move |b| (base + a, base + b)));
    Digraph::new(9, clique(0).chain(clique(4)).chain([(3, 4), (4, 3)]))
}

#[test]
fn louvain_finds_the_two_cliques_and_leaves_the_lone_node_alone() {
    let groups = louvain(&barbell());
    assert_eq!(groups[..4], [groups[0]; 4]);
    assert_eq!(groups[4..8], [groups[4]; 4]);
    assert_ne!(groups[0], groups[4]);
    assert!(groups[8] != groups[0] && groups[8] != groups[4]);
}

#[test]
fn louvain_labels_each_community_by_its_smallest_node_and_raises_modularity() {
    let graph = barbell();
    let groups = louvain(&graph);
    assert_eq!(groups, [0, 0, 0, 0, 4, 4, 4, 4, 8]);
    let alone: Vec<usize> = (0..9).collect();
    assert!(modularity(&graph, &groups) > modularity(&graph, &alone));
    assert!((modularity(&graph, &groups) - 11.0 / 26.0).abs() < 1e-12);
}

#[test]
fn a_weighted_graph_sums_a_repeated_edge_and_louvain_follows_the_weight() {
    let graph = Digraph::weighted(4, [(0, 1, 1.0), (0, 1, 4.0), (2, 3, 5.0), (1, 2, 1.0), (1, 2, 0.5)]);
    assert_eq!(sssp(&graph, 0), [0.0, 5.0, 6.5, 11.5]);
    assert_eq!(louvain(&graph), [0, 0, 2, 2]);
}

/// A ring of `count` four-cliques, each joined to the next by one edge both ways.
fn ring(count: usize) -> Digraph {
    let clique =
        |base: usize| (0..4).flat_map(move |a| (0..4).filter(move |&b| b != a).map(move |b| (base + a, base + b)));
    let joins = (0..count).flat_map(move |c| {
        let (from, to) = (4 * c + 3, 4 * ((c + 1) % count));
        [(from, to), (to, from)]
    });
    Digraph::new(4 * count, (0..count).flat_map(|c| clique(4 * c)).chain(joins))
}

#[test]
fn louvain_tolerance_stops_a_level_before_its_fixpoint() {
    let graph = ring(8);
    let exact = louvain_within(&graph, 0.0);
    let early = louvain_within(&graph, f64::INFINITY);
    assert_ne!(early, exact);
    assert!(modularity(&graph, &early) < modularity(&graph, &exact));
}

#[test]
fn louvain_default_tolerance_keeps_the_modularity_of_the_fixpoint() {
    for graph in [barbell(), ring(8), ring(40)] {
        let (kept, exact) = (louvain(&graph), louvain_within(&graph, 0.0));
        assert!(modularity(&graph, &kept) >= modularity(&graph, &exact) - TOLERANCE);
    }
}
