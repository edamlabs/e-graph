//! egraph core: a graph and its view in, a projection out. Pure: no I/O, no threads, no clock.
//!
//! The `dependency-layers` method derives from the Atlas 3D view of Archify (<https://github.com/tt-a1i/archify>).

pub mod algo;
pub mod error;
pub mod model;

mod catalog;
mod emit;
mod fold;
mod lift;
mod strategy;
mod totals;
mod tree;

use crate::catalog::Catalog;
use crate::emit::Emit;
use crate::error::Error;
use crate::fold::Fold;
use crate::lift::Lift;
use crate::model::graph::Graph;
use crate::model::projection::Projection;
use crate::model::view::{self, Cut, View};
use crate::strategy::Ground;
use crate::totals::Census;
use crate::tree::Tree;

/// Check a graph against its view; the first violation, with its stable code.
///
/// # Errors
/// Any contract violation: schema, duplicate id, unknown parent, containment cycle, label without role, role
/// violation, edge or signal naming an unknown node.
pub fn validate(graph: &Graph, view: &View) -> Result<(), Error> {
    Tree::build(graph, view).map(|_| ())
}

/// Project a graph through its view and cut.
///
/// # Errors
/// The same violations [`validate`] reports, and a cut naming an id that is not a container.
pub fn project(graph: &Graph, view: &View, cut: &Cut) -> Result<Projection, Error> {
    let tree = Tree::build(graph, view)?;
    let fold = Fold::build(graph, view, &tree, cut)?;
    let (relations, tiebreak) = match &view.strategy {
        view::Strategy::DependencyLayers {
            relations, tiebreak, ..
        } => (Some(relations.as_slice()), tiebreak.as_deref()),
        view::Strategy::Containment => (None, None),
    };
    let catalog = Catalog::build(graph, view, &tree, &fold, relations.is_none());
    let lift = Lift::build(graph, &tree, &catalog, relations);
    let census = Census::build(graph, view, &tree);
    let ground = Ground {
        names: catalog
            .containers
            .iter()
            .map(|&c| {
                let node = &graph.nodes[c];
                tiebreak
                    .and_then(|key| node.props.as_ref()?.get(key)?.as_str())
                    .unwrap_or(node.name.as_str())
            })
            .collect(),
        sizes: catalog.containers.iter().map(|&c| census.size(c)).collect(),
        edges: &lift.edges,
        first: &lift.first,
    };
    let shape = strategy::of(&view.strategy).run(&ground);
    let (mut signals, strongest) = totals::signals(graph, &tree, &catalog);
    let cycles = matches!(
        view.strategy,
        view::Strategy::DependencyLayers {
            emit_cycle_signals: true,
            ..
        }
    );
    signals.extend(cycles.then(|| totals::cycles(&shape)).into_iter().flatten());
    let emit = Emit {
        graph,
        view,
        tree: &tree,
        catalog: &catalog,
        fold: &fold,
        census: &census,
        shape: &shape,
    };
    let mut projection = emit.run(lift, signals, &strongest);
    totals::raise(&mut projection);
    Ok(projection)
}
