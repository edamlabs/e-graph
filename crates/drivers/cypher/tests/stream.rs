//! The Bolt load holds one batch, not the graph: the client's peak resident set while every parameter row of a graph is
//! produced and dropped batch by batch.
//!
//! The graph itself is the input and stays in memory; what is bounded is everything the load builds beside it. The
//! measure is the process's high-water mark above its level before the load (a counting allocator needs `unsafe`,
//! which the workspace forbids).

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use std::sync::{Mutex, PoisonError};

use egraph_core::model::graph::Graph;
use egraph_cypher::bank::server::BATCH;
use egraph_cypher::bolt;
use egraph_cypher::flat::{self, EdgeRow, NodeRow};
use egraph_cypher::mapping::Mapping;
use egraph_cypher::memory;
use egraph_naming::{Mode, Scope};

/// Tests share one process, so one resident set: a test holds this from building its graph to its measure.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const NODES: usize = 250_000;
const EDGES: usize = 1_000_000;
/// What a batch of 10,000 rows takes as parameters, with room: the bound the load is held to, independent of the graph.
const BOUND_KB: u64 = 64 << 10;

fn graph() -> Graph {
    let nodes = (0..NODES)
        .map(|i| NodeRow {
            id: format!("node-{i}"),
            label: ["Person", "Place", "Post"][i % 3].to_owned(),
            name: format!("name {i}"),
            parent: None,
            metrics: "{}".to_owned(),
            props: Some(r#"{"k":"v"}"#.to_owned()),
            source: None,
            traits: "{}".to_owned(),
        })
        .collect();
    let edges = (0..EDGES)
        .map(|i| EdgeRow {
            from: format!("node-{}", i % NODES),
            to: format!("node-{}", (i * 7 + 1) % NODES),
            label: ["KNOWS", "LIKES"][i % 2].to_owned(),
            weight: 1.0,
            props: None,
        })
        .collect();
    flat::graph(nodes, edges).unwrap()
}

/// How far the resident set of this process rose above its level before `work`, in kB.
fn peak_over(work: impl FnOnce()) -> u64 {
    memory::reset();
    let base = memory::resident().unwrap();
    work();
    memory::high_water().unwrap().saturating_sub(base)
}

fn mapped(mode: Mode) -> Mapping {
    Mapping {
        mode,
        prefix: None,
        scope: Some("bench".parse::<Scope>().unwrap()),
    }
}

/// Every batch the typed load sends, dropped as it goes: the producers the drivers hand to `Bolt::batches_with`.
fn drain_typed(graph: &Graph) {
    let cut = mapped(Mode::Typed).cut(graph).unwrap();
    for group in &cut.nodes {
        bolt::chunked(bolt::node_params(group.nodes(graph)), BATCH).for_each(|batch| drop(batch.unwrap()));
    }
    for group in &cut.edges {
        bolt::chunked(bolt::edge_params(group.edges(graph)), BATCH).for_each(|batch| drop(batch.unwrap()));
    }
}

/// Every batch the flat load sends, dropped as it goes.
fn drain_flat(graph: &Graph) {
    bolt::chunked(bolt::node_params(graph.nodes.iter()), BATCH).for_each(|batch| drop(batch.unwrap()));
    bolt::chunked(bolt::edge_params(graph.edges.iter()), BATCH).for_each(|batch| drop(batch.unwrap()));
}

#[test]
fn typed_load_holds_a_batch_not_the_graph() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let graph = graph();
    let peak = peak_over(|| drain_typed(&graph));
    assert!(
        peak < BOUND_KB,
        "typed peak {} MiB over the graph, bound {} MiB",
        peak >> 10,
        BOUND_KB >> 10
    );
}

#[test]
fn flat_load_holds_a_batch_not_the_graph() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let graph = graph();
    let peak = peak_over(|| drain_flat(&graph));
    assert!(
        peak < BOUND_KB,
        "flat peak {} MiB over the graph, bound {} MiB",
        peak >> 10,
        BOUND_KB >> 10
    );
}
