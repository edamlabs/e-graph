//! egraph core: a graph and its view in, a projection out. Pure: no I/O, no threads, no clock.
//!
//! The `dependency-layers` method derives from the Atlas 3D view of Archify (<https://github.com/tt-a1i/archify>).

pub mod algo;
pub mod error;
pub mod hash;
pub mod load;
pub mod lookup;
pub mod model;

mod catalog;
mod check;
mod emit;
mod fold;
mod lift;
mod merge;
mod relabel;
mod rollup;
mod strategy;
mod totals;
mod tree;

use crate::catalog::Catalog;
use crate::emit::Emit;
use crate::error::Error;
use crate::fold::Fold;
use crate::lift::Lift;
use crate::merge::Merge;
use crate::model::annotation::Document;
use crate::model::graph::Graph;
use crate::model::projection::Projection;
use crate::model::relabel::{Relabel, Relabeled};
use crate::model::view::{self, Cut, View};
use crate::relabel::Relabeling;
use crate::rollup::Rollup;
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

/// Merge annotation documents into a graph: one writer per namespace, in whatever order the documents come.
///
/// # Errors
/// A document of another schema, a namespace the graph or another document already holds, a digest that is not the
/// graph's, and every violation [`validate`] reports about annotations.
pub fn merge(graph: Graph, documents: &[Document]) -> Result<Graph, Error> {
    Merge::run(graph, documents)
}

/// Rename the labels of a graph's nodes and edges by a `relabel/0.1` map: unmapped labels stay, ids and endpoints are
/// untouched, and the keys that matched no label come back beside the graph.
///
/// # Errors
/// A document of another schema, and a label renamed to nothing.
pub fn relabel(graph: Graph, rules: &Relabel) -> Result<Relabeled, Error> {
    Relabeling::run(graph, rules)
}

/// The hex SHA-256 of the graph's canonical JSON without its namespaces, annotations and annotation errors: what an
/// annotation document names as the graph it read.
#[must_use]
pub fn digest(graph: &Graph) -> String {
    Merge::digest(graph)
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
    let rollup = Rollup::build(graph, view, &tree);
    let traits = Rollup::traits(graph, &tree);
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
        parent: catalog
            .containers
            .iter()
            .map(|&c| tree.parent[c].and_then(|p| catalog.container[p]))
            .collect(),
        depth: catalog.containers.iter().map(|&c| tree.depth[c]).collect(),
        units: catalog.containers.iter().map(|&c| census.totals(c).units).collect(),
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
        rollup: &rollup,
        traits: &traits,
        shape: &shape,
    };
    let mut projection = emit.run(lift, signals, &strongest);
    totals::raise(&mut projection);
    Ok(projection)
}

#[cfg(test)]
mod tests;
