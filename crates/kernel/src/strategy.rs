//! A strategy turns the container graph into a drawn tree. New strategies are one file and one dispatch row.

pub mod containment;
pub mod layers;

use std::collections::BTreeMap;

use crate::model::view;
use crate::strategy::containment::Containment;
use crate::strategy::layers::Layers;

/// What every strategy reads: the listed containers, in projection order, and their aggregated relations.
#[derive(Debug)]
pub(crate) struct Ground<'a> {
    pub names: Vec<&'a str>,
    pub sizes: Vec<f64>,
    pub edges: &'a BTreeMap<(usize, usize), f64>,
    /// First unit link behind each edge: breaks ties between equal edges independently of input order.
    pub first: &'a BTreeMap<(usize, usize), (usize, usize)>,
    /// The listed container that contains each one, if any.
    pub parent: Vec<Option<usize>>,
    /// Containers above each one in the containment.
    pub depth: Vec<usize>,
    /// Units below each container, folded ones included.
    pub units: Vec<usize>,
}

/// The tree a strategy draws over the containers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape {
    pub tree_parent: Vec<Option<usize>>,
    pub root: Vec<usize>,
    pub rank: Vec<usize>,
    pub layer: Vec<usize>,
    pub component: Vec<usize>,
    pub in_cycle: Vec<bool>,
    pub trunk: Option<usize>,
    pub reach: Vec<usize>,
    pub fan_in: Vec<usize>,
    pub fan_out: Vec<usize>,
    pub branch_weight: Vec<f64>,
    /// Container edges that are not branches, in `(from, to)` order.
    pub threads: Vec<(usize, usize, f64)>,
}

/// A way to grow the drawn tree from the container graph.
pub(crate) trait Strategy {
    /// The shape of the tree over the ground.
    fn run(&self, ground: &Ground<'_>) -> Shape;
}

/// The strategy a view asks for.
pub(crate) fn of(spec: &view::Strategy) -> Box<dyn Strategy> {
    match spec {
        view::Strategy::DependencyLayers { .. } => Box::new(Layers),
        view::Strategy::Containment => Box::new(Containment),
    }
}
