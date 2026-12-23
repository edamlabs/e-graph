//! Step 7: the computed parts assembled into a projection, in contract order.

use crate::catalog::Catalog;
use crate::fold::Fold;
use crate::lift::Lift;
use crate::model::annotation::{Layers, Values};
use crate::model::graph::{Graph, Node};
use crate::model::number::{Number, Slot};
use crate::model::projection::{self, Container, Element, Link, Projection, Signal, Stats, Thread, Unit};
use crate::model::view::View;
use crate::rollup::Rollup;
use crate::strategy::Shape;
use crate::synthetic::Synthetic;
use crate::totals::Census;
use crate::tree::Tree;

/// Label of the unit that stands for a container's units once the unit budget aggregates them.
const AGGREGATE_LABEL: &str = "aggregate";

/// Everything a projection is made of, computed.
pub(crate) struct Emit<'a> {
    pub graph: &'a Graph,
    pub view: &'a View,
    pub tree: &'a Tree<'a>,
    pub catalog: &'a Catalog,
    pub fold: &'a Fold,
    pub census: &'a Census,
    pub rollup: &'a Rollup,
    pub traits: &'a Rollup,
    pub shape: &'a Shape,
}

impl Emit<'_> {
    fn node(&self, n: usize) -> &Node {
        &self.graph.nodes[n]
    }

    /// What the preloaded namespaces say about a node itself.
    fn own(&self, n: usize) -> Layers {
        self.preloaded(self.graph.annotations.nodes.get(&self.node(n).id))
    }

    /// The layers of the namespaces the view preloads.
    fn preloaded(&self, layers: Option<&Layers>) -> Layers {
        layers
            .into_iter()
            .flatten()
            .filter(|(name, _)| self.view.preloads(name))
            .map(|(name, values)| (name.clone(), values.clone()))
            .collect()
    }

    /// The traits roll-up of a node, flat.
    fn trait_rollup(&self, n: usize) -> Values {
        self.graph
            .intrinsics
            .as_ref()
            .map_or_else(Values::new, |i| self.traits.of_one(n, &i.name))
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
                collapsed: self.fold.collapsed[c],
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
                score: shape.score.as_ref().map(|score| Number(score[i])),
                totals: self.census.totals(c),
                source: self.node(c).source.clone(),
                traits: self.node(c).traits.clone(),
                trait_rollup: self.trait_rollup(c),
                annotations: self.own(c),
                rollup: self.rollup.of(c),
            })
            .collect()
    }

    fn units(&self) -> Vec<Unit> {
        let size = self.view.metrics.unit_size.as_deref();
        self.catalog
            .units
            .iter()
            .zip(&self.catalog.aggregate)
            .map(|(&u, aggregate)| Unit {
                id: aggregate.map_or_else(|| self.node(u).id.clone(), |a| Synthetic::units(&self.node(a.owner).id)),
                name: aggregate.map_or_else(|| self.node(u).name.clone(), |a| format!("{} units", a.count)),
                label: aggregate.map_or_else(|| self.node(u).label.clone(), |_| AGGREGATE_LABEL.into()),
                container: self.tree.parent[u]
                    .and_then(|p| self.catalog.container[p])
                    .unwrap_or_default(),
                size: Number(aggregate.map_or_else(|| self.node(u).metric(size), |a| a.size)),
                aggregated: aggregate.is_some(),
                source: aggregate.is_none().then(|| self.node(u).source.clone()).flatten(),
                traits: aggregate.map_or_else(|| self.node(u).traits.clone(), |_| Values::new()),
                trait_rollup: aggregate.map_or_else(|| self.trait_rollup(u), |_| Values::new()),
                annotations: aggregate.map_or_else(|| self.own(u), |_| Layers::new()),
                rollup: aggregate.map_or_else(|| self.rollup.of(u), |_| Layers::new()),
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
                traits: self.node(e).traits.clone(),
                annotations: self.own(e),
            })
            .collect()
    }

    /// The projection, from the lifted links and the translated signals.
    pub fn run(&self, lift: Lift, signals: Vec<Signal>, strongest: &[Slot]) -> Projection {
        let shape = self.shape;
        let mut namespaces: Vec<_> = (self.graph.namespaces.iter())
            .filter(|ns| self.view.preloads(&ns.name))
            .cloned()
            .collect();
        namespaces.sort_by(|a, b| a.name.cmp(&b.name));
        let mut annotation_errors = self.graph.annotation_errors.clone();
        annotation_errors.sort();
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
                other_links: Number(lift.other),
            },
            intrinsics: self.graph.intrinsics.clone(),
            namespaces,
            annotations: self.preloaded(Some(&self.graph.annotations.graph)),
            annotation_errors,
            theme: self.view.theme.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
