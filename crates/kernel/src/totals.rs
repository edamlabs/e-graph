//! What lies below each container, and the graph's signals translated to projection indices.

use crate::catalog::Catalog;
use crate::model::graph::{Graph, Severity};
use crate::model::number::{Number, Slot};
use crate::model::projection::{Projection, Signal, Totals};
use crate::model::view::{Role, View};
use crate::strategy::Shape;
use crate::synthetic::Synthetic;
use crate::tree::Tree;

/// Per graph node, the figures of everything below it.
#[derive(Debug)]
pub(crate) struct Census {
    containers: Vec<usize>,
    units: Vec<usize>,
    elements: Vec<usize>,
    size: Vec<f64>,
    worst: Vec<Option<Severity>>,
}

impl Census {
    fn ancestors<'a>(tree: &'a Tree<'a>, node: usize) -> impl Iterator<Item = usize> + 'a {
        std::iter::successors(tree.parent[node], |&p| tree.parent[p])
    }

    /// Counts and sizes rolled up the containment, worst severity of the signals naming each node or anything below.
    pub fn build(graph: &Graph, view: &View, tree: &Tree) -> Self {
        let n = graph.nodes.len();
        let mut census = Self {
            containers: vec![0; n],
            units: vec![0; n],
            elements: vec![0; n],
            size: vec![0.0; n],
            worst: vec![None; n],
        };
        let unit_size = view.metrics.unit_size.as_deref();
        (0..n).for_each(|node| {
            let ups = Self::ancestors(tree, node);
            match tree.role[node] {
                Role::Container => ups.for_each(|a| census.containers[a] += 1),
                Role::Unit => {
                    let size = graph.nodes[node].metric(unit_size);
                    ups.for_each(|a| {
                        census.units[a] += 1;
                        census.size[a] += size;
                    });
                }
                Role::Element => ups.for_each(|a| census.elements[a] += 1),
            }
        });
        graph.signals.iter().for_each(|signal| {
            signal.nodes.iter().map(|id| tree.index[id.as_str()]).for_each(|node| {
                std::iter::once(node).chain(Self::ancestors(tree, node)).for_each(|a| {
                    census.worst[a] = census.worst[a].max(Some(signal.severity));
                });
            });
        });
        census
    }

    /// Totals of a container node.
    pub fn totals(&self, node: usize) -> Totals {
        Totals {
            containers: self.containers[node],
            units: self.units[node],
            elements: self.elements[node],
            size: Number(self.size[node]),
            worst_severity: self.worst[node],
        }
    }

    /// Accumulated size of a container node.
    pub fn size(&self, node: usize) -> f64 {
        self.size[node]
    }
}

/// Graph signals as projection signals, and each element's most severe signal (lowest index on a tie).
pub(crate) fn signals(graph: &Graph, tree: &Tree, catalog: &Catalog) -> (Vec<Signal>, Vec<Slot>) {
    let mut strongest: Vec<Option<(Severity, usize)>> = vec![None; catalog.elements.len()];
    let translated = graph
        .signals
        .iter()
        .enumerate()
        .map(|(i, signal)| {
            let nodes: Vec<usize> = signal.nodes.iter().map(|id| tree.index[id.as_str()]).collect();
            let pick = |role: Role, slot: &dyn Fn(usize) -> Option<usize>| {
                let mut out: Vec<usize> = nodes
                    .iter()
                    .filter(|&&n| tree.role[n] == role)
                    .filter_map(|&n| slot(n))
                    .collect();
                out.sort_unstable();
                out.dedup();
                out
            };
            let containers = pick(Role::Container, &|n| catalog.container[n]);
            let units = pick(Role::Unit, &|n| catalog.slot[n]);
            let elements = pick(Role::Element, &|n| catalog.slot[n]);
            for &e in &elements {
                if strongest[e].is_none_or(|(severity, _)| signal.severity > severity) {
                    strongest[e] = Some((signal.severity, i));
                }
            }
            let mut links: Vec<[usize; 2]> = signal
                .edges
                .iter()
                .filter_map(|[a, b]| {
                    catalog.unit[tree.index[a.as_str()]]
                        .zip(catalog.unit[tree.index[b.as_str()]])
                        .map(|(x, y)| [x, y])
                })
                .collect();
            links.sort_unstable();
            links.dedup();
            Signal {
                id: signal.id.clone(),
                kind: signal.kind.clone(),
                severity: signal.severity,
                message: signal.message.clone(),
                containers,
                units,
                elements,
                links,
            }
        })
        .collect();
    (
        translated,
        strongest.into_iter().map(|s| Slot(s.map(|(_, i)| i))).collect(),
    )
}

/// One `graph/cycle` signal per cycle group, naming its containers, in group order.
pub(crate) fn cycles(shape: &Shape) -> Vec<Signal> {
    let groups = shape.component.iter().copied().max().map_or(0, |g| g + 1);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); groups];
    for (container, &group) in shape.component.iter().enumerate() {
        members[group].push(container);
    }
    members
        .into_iter()
        .enumerate()
        .filter(|(_, containers)| containers.len() > 1)
        .map(|(group, containers)| Signal {
            id: Synthetic::cycle(group),
            kind: "graph/cycle".into(),
            severity: Severity::Info,
            message: Some(format!("{} containers lean on each other", containers.len())),
            containers,
            units: Vec::new(),
            elements: Vec::new(),
            links: Vec::new(),
        })
        .collect()
}

/// Signals that name projection containers directly (cycle signals) raise those containers' worst severity.
pub(crate) fn raise(projection: &mut Projection) {
    let named: Vec<(usize, Severity)> = projection
        .signals
        .iter()
        .filter(|signal| signal.kind == "graph/cycle")
        .flat_map(|signal| signal.containers.iter().map(move |&c| (c, signal.severity)))
        .collect();
    for (container, severity) in named {
        let worst = &mut projection.containers[container].totals.worst_severity;
        *worst = (*worst).max(Some(severity));
    }
}
