//! The validated containment forest: every node's role, parent, depth and path. Building it is validation.

use std::collections::HashMap;

use foldhash::fast::RandomState;

use crate::check::Check;
use crate::error::{Code, Error};
use crate::model::graph::{self, Graph};
use crate::model::view::{self, Role, View};
use crate::synthetic::Synthetic;

/// Node index by id; `foldhash` because `SipHash` dominated the O(E) endpoint lookups.
pub(crate) type Ids<'g> = HashMap<&'g str, usize, RandomState>;

/// 2^53: the largest integer a JS number holds exactly; each weight and size stays at or below it, so every sum is finite. Sums may pass it and lose integer precision.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// The graph's nodes indexed, with containment checked against the roles.
#[derive(Debug)]
pub(crate) struct Tree<'g> {
    /// Node index by id, borrowing the graph's ids.
    pub index: Ids<'g>,
    pub role: Vec<Role>,
    pub parent: Vec<Option<usize>>,
    pub depth: Vec<usize>,
    /// Slash path of every container; empty for units and elements, which nothing reads it for.
    pub path: Vec<String>,
    /// Node indices of every edge's `(from, to)`, in graph order: resolved once, here, where they are validated.
    pub ends: Vec<(usize, usize)>,
}

impl<'g> Tree<'g> {
    pub fn build_index(graph: &'g Graph) -> Result<Ids<'g>, Error> {
        let mut index = HashMap::with_capacity_and_hasher(graph.nodes.len(), RandomState::default());
        graph.nodes.iter().enumerate().try_for_each(|(i, node)| {
            index.insert(node.id.as_str(), i).map_or(Ok(()), |_| {
                Err(Error::new(Code::DuplicateId, format!("node id `{}` repeats", node.id)))
            })
        })?;
        (graph.nodes.iter().map(|node| &node.id))
            .chain(graph.signals.iter().map(|signal| &signal.id))
            .find(|id| Synthetic::reserves(id))
            .map_or(Ok(()), |id| {
                Err(Error::new(
                    Code::ReservedId,
                    format!("id `{id}` has the shape of an id the core mints (`*#units`, `cycle:*`)"),
                ))
            })?;
        Ok(index)
    }

    fn build_roles(graph: &Graph, view: &View) -> Result<Vec<Role>, Error> {
        graph
            .nodes
            .iter()
            .map(|node| {
                view.roles.get(&node.label).copied().ok_or_else(|| {
                    Error::new(
                        Code::UnknownRole,
                        format!("label `{}` of node `{}` has no role", node.label, node.id),
                    )
                })
            })
            .collect()
    }

    fn build_parents(graph: &Graph, index: &Ids<'_>, role: &[Role]) -> Result<Vec<Option<usize>>, Error> {
        graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| {
                let parent = node
                    .parent
                    .as_ref()
                    .map(|id| {
                        index.get(id.as_str()).copied().ok_or_else(|| {
                            Error::new(
                                Code::UnknownParent,
                                format!("parent `{id}` of node `{}` does not exist", node.id),
                            )
                        })
                    })
                    .transpose()?;
                let allowed = matches!(
                    (role[i], parent.map(|p| role[p])),
                    (Role::Container, None | Some(Role::Container))
                        | (Role::Unit, Some(Role::Container))
                        | (Role::Element, Some(Role::Unit))
                );
                allowed.then_some(parent).ok_or_else(|| {
                    Error::new(
                        Code::RoleViolation,
                        format!("node `{}` cannot sit under its parent by role", node.id),
                    )
                })
            })
            .collect()
    }

    /// Depth (containers above) and path of every node, failing on a containment cycle. Each node is walked once.
    fn build_depths(
        graph: &Graph,
        parent: &[Option<usize>],
        role: &[Role],
    ) -> Result<(Vec<usize>, Vec<String>), Error> {
        let n = parent.len();
        let mut depth = vec![0; n];
        let mut path = vec![String::new(); n];
        let mut seen: Vec<Option<usize>> = vec![None; n];
        (0..n).try_for_each(|start| {
            let mut chain = Vec::new();
            let mut at = Some(start);
            while let Some(node) = at {
                match seen[node] {
                    Some(walk) if walk == start => {
                        return Err(Error::new(
                            Code::ContainmentCycle,
                            format!("containment of `{}` loops", graph.nodes[node].id),
                        ));
                    }
                    Some(_) => break,
                    None => {
                        seen[node] = Some(start);
                        chain.push(node);
                        at = parent[node];
                    }
                }
            }
            chain.iter().rev().for_each(|&node| {
                let above = parent[node].filter(|&p| role[p] == Role::Container);
                depth[node] = parent[node].map_or(0, |p| depth[p] + usize::from(above.is_some()));
                let name = &graph.nodes[node].name;
                if role[node] == Role::Container {
                    path[node] = above.map_or_else(|| name.clone(), |p| format!("{}/{name}", path[p]));
                }
            });
            Ok(())
        })?;
        Ok((depth, path))
    }

    /// Edge endpoints as node indices (O(E) lookups), signals checked against the index.
    fn build_references(graph: &Graph, index: &Ids<'_>) -> Result<Vec<(usize, usize)>, Error> {
        let missing =
            |code: Code, owner: &str, id: &str| Error::new(code, format!("{owner} names unknown node `{id}`"));
        let ends = graph
            .edges
            .iter()
            .map(|edge| {
                let find = |id: &String| {
                    index
                        .get(id.as_str())
                        .copied()
                        .ok_or_else(|| missing(Code::UnknownEdgeNode, "an edge", id))
                };
                Ok((find(&edge.from)?, find(&edge.to)?))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        graph.signals.iter().try_for_each(|signal| {
            signal
                .nodes
                .iter()
                .chain(signal.edges.iter().flatten())
                .find(|id| !index.contains_key(id.as_str()))
                .map_or(Ok(()), |id| {
                    Err(missing(Code::UnknownSignalNode, &format!("signal `{}`", signal.id), id))
                })
        })?;
        Ok(ends)
    }

    /// Edge weights in (0, 2^53]; the size metrics the view names in [0, 2^53]. Any other metric is free.
    fn build_numbers(graph: &Graph, view: &View) -> Result<(), Error> {
        graph
            .edges
            .iter()
            .find(|edge| !(edge.weight > 0.0 && edge.weight <= EXACT))
            .map_or(Ok(()), |edge| {
                Err(Error::new(
                    Code::InvalidWeight,
                    format!(
                        "edge `{}` → `{}` weighs {}, outside (0, 2^53]",
                        edge.from, edge.to, edge.weight
                    ),
                ))
            })?;
        let sizes = [&view.metrics.unit_size, &view.metrics.element_size];
        graph
            .nodes
            .iter()
            .flat_map(|node| {
                sizes
                    .iter()
                    .filter_map(|key| key.as_deref())
                    .filter_map(move |key| node.metrics.get(key).map(|&v| (node, key, v)))
            })
            .find(|&(_, _, v)| !(0.0..=EXACT).contains(&v))
            .map_or(Ok(()), |(node, key, v)| {
                Err(Error::new(
                    Code::InvalidMetric,
                    format!("node `{}` has {key} = {v}, outside [0, 2^53]", node.id),
                ))
            })
    }

    /// The forest of a graph read through a view, or the first contract violation found.
    pub fn build(graph: &'g Graph, view: &View) -> Result<Self, Error> {
        [
            (graph.schema.as_str(), graph::SCHEMA),
            (view.schema.as_str(), view::SCHEMA),
        ]
        .into_iter()
        .find(|(found, wanted)| found != wanted)
        .map_or(Ok(()), |(found, wanted)| {
            Err(Error::new(
                Code::UnsupportedSchema,
                format!("schema `{found}`, expected `{wanted}`"),
            ))
        })?;
        let index = Self::build_index(graph)?;
        let role = Self::build_roles(graph, view)?;
        let parent = Self::build_parents(graph, &index, &role)?;
        let (depth, path) = Self::build_depths(graph, &parent, &role)?;
        let ends = Self::build_references(graph, &index)?;
        Self::build_numbers(graph, view)?;
        Check::run(graph, &index)?;
        Ok(Self {
            index,
            role,
            parent,
            depth,
            path,
            ends,
        })
    }

    /// Every node's children in compressed rows: node `i`'s are `below[start[i]..start[i + 1]]`, in graph order.
    pub fn children(&self) -> (Vec<usize>, Vec<usize>) {
        let n = self.parent.len();
        let mut start = vec![0_usize; n + 1];
        self.parent.iter().flatten().for_each(|&p| start[p + 1] += 1);
        (0..n).for_each(|i| start[i + 1] += start[i]);
        let mut fill = start.clone();
        let mut below = vec![0_usize; start[n]];
        self.parent.iter().enumerate().for_each(|(child, parent)| {
            if let Some(p) = *parent {
                below[fill[p]] = child;
                fill[p] += 1;
            }
        });
        (start, below)
    }
}
