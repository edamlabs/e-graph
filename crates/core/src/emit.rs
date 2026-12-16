//! Step 7: the computed parts assembled into a projection, in contract order.

use crate::catalog::Catalog;
use crate::lift::Lift;
use crate::model::graph::{Graph, Node};
use crate::model::number::{Number, Slot};
use crate::model::projection::{self, Container, Element, Link, Projection, Signal, Stats, Thread, Unit};
use crate::model::view::View;
use crate::strategy::Shape;
use crate::totals::Census;
use crate::tree::Tree;

/// Everything a projection is made of, computed.
pub(crate) struct Emit<'a> {
    pub graph: &'a Graph,
    pub view: &'a View,
    pub tree: &'a Tree,
    pub catalog: &'a Catalog,
    pub census: &'a Census,
    pub shape: &'a Shape,
}

impl Emit<'_> {
    fn node(&self, n: usize) -> &Node {
        &self.graph.nodes[n]
    }

    fn containers(&self) -> Vec<Container> {
        let (tree, catalog, shape) = (self.tree, self.catalog, self.shape);
        catalog
            .containers
            .iter()
            .enumerate()
            .map(|(i, &c)| Container {
                id: self.node(c).id.clone(),
                name: self.node(c).name.clone(),
                label: self.node(c).label.clone(),
                path: tree.path[c].clone(),
                depth: tree.depth[c],
                containment_parent: Slot(tree.parent[c].and_then(|p| catalog.container[p])),
                collapsed: false,
                tree_parent: Slot(shape.tree_parent[i]),
                root: shape.root[i],
                rank: shape.rank[i],
                layer: shape.layer[i],
                component: shape.component[i],
                in_cycle: shape.in_cycle[i],
                trunk: shape.trunk == Some(i),
                branch_weight: Number(shape.branch_weight[i]),
                reach: shape.reach[i],
                fan_in: shape.fan_in[i],
                fan_out: shape.fan_out[i],
                totals: self.census.totals(c),
                source: self.node(c).source.clone(),
            })
            .collect()
    }

    fn units(&self) -> Vec<Unit> {
        let size = self.view.metrics.unit_size.as_deref();
        self.catalog
            .units
            .iter()
            .map(|&u| Unit {
                id: self.node(u).id.clone(),
                name: self.node(u).name.clone(),
                label: self.node(u).label.clone(),
                container: self.tree.parent[u]
                    .and_then(|p| self.catalog.container[p])
                    .unwrap_or_default(),
                size: Number(self.node(u).metric(size)),
                aggregated: false,
                source: self.node(u).source.clone(),
            })
            .collect()
    }

    fn elements(&self, strongest: &[Slot]) -> Vec<Element> {
        let size = self.view.metrics.element_size.as_deref();
        self.catalog
            .elements
            .iter()
            .zip(strongest)
            .map(|(&e, &signal)| Element {
                id: self.node(e).id.clone(),
                name: self.node(e).name.clone(),
                label: self.node(e).label.clone(),
                unit: self.catalog.unit[e].unwrap_or_default(),
                size: Number(self.node(e).metric(size)),
                signal,
                source: self.node(e).source.clone(),
            })
            .collect()
    }

    /// The projection, from the lifted links and the translated signals.
    pub fn run(&self, lift: Lift, signals: Vec<Signal>, strongest: &[Slot]) -> Projection {
        let shape = self.shape;
        Projection {
            schema: projection::SCHEMA,
            domain: self.graph.domain.clone(),
            title: self.graph.title.clone(),
            strategy: self.view.strategy.name(),
            containers: self.containers(),
            units: self.units(),
            elements: self.elements(strongest),
            links: lift
                .links
                .into_iter()
                .map(|((from, to, label), w)| Link {
                    from,
                    to,
                    label,
                    weight: Number(w),
                })
                .collect(),
            threads: shape
                .threads
                .iter()
                .map(|&(from, to, w)| Thread {
                    from,
                    to,
                    weight: Number(w),
                })
                .collect(),
            signals,
            stats: Stats {
                ranks: shape.rank.iter().max().map_or(0, |r| r + 1),
                has_cycles: shape.in_cycle.iter().any(|&c| c),
                inside_links: Number(lift.inside),
                branch_links: Number(shape.branch_weight.iter().sum()),
                thread_links: Number(shape.threads.iter().map(|&(_, _, w)| w).sum()),
            },
            theme: self.view.theme.clone(),
        }
    }
}
