//! Annotations against their graph: each namespace declared once, every value under a declared namespace on a known
//! node (or the graph), and every value fitting the roll-up its namespace declares for the key. Traits the same way
//! against the graph's intrinsics, whose name no annotation namespace may take.

use std::collections::HashMap;

use crate::error::{Code, Error};
use crate::model::annotation::Layers;
use crate::model::annotation::Namespace;
use crate::model::graph::Graph;
use crate::tree::Ids;

/// The annotation rules of a graph.
pub(crate) struct Check;

type Declared<'g> = HashMap<&'g str, &'g Namespace>;

impl Check {
    fn run_declared(graph: &Graph) -> Result<Declared<'_>, Error> {
        let mut declared: Declared<'_> = HashMap::with_capacity(graph.namespaces.len());
        graph.namespaces.iter().try_for_each(|namespace| {
            declared.insert(namespace.name.as_str(), namespace).map_or(Ok(()), |_| {
                Err(Error::new(
                    Code::DuplicateNamespace,
                    format!("namespace `{}` is declared twice", namespace.name),
                ))
            })
        })?;
        Ok(declared)
    }

    /// The layers of a node (`Some(id)`, values must fit their roll-up) or of the graph (`None`).
    fn run_layers(layers: &Layers, node: Option<&str>, declared: &Declared<'_>) -> Result<(), Error> {
        let owner = || node.map_or_else(|| "the graph".to_owned(), |id| format!("node `{id}`"));
        layers.iter().try_for_each(|(name, values)| {
            let namespace = declared.get(name.as_str()).ok_or_else(|| {
                Error::new(
                    Code::UndeclaredNamespace,
                    format!("{} carries values under undeclared namespace `{name}`", owner()),
                )
            })?;
            values
                .iter()
                .filter(|_| node.is_some())
                .find_map(|(key, value)| {
                    namespace
                        .rollup
                        .get(key)
                        .filter(|how| !how.fits(value))
                        .map(|how| (key, value, how))
                })
                .map_or(Ok(()), |(key, value, how)| {
                    Err(Error::new(
                        Code::InvalidRollup,
                        format!(
                            "{}: `{name}.{key}` is {value}, which its {how:?} roll-up cannot take",
                            owner()
                        ),
                    ))
                })
        })
    }

    /// Traits only under declared intrinsics, each fitting its roll-up; the intrinsics' name is the domain's alone.
    fn run_intrinsics(graph: &Graph, declared: &Declared<'_>) -> Result<(), Error> {
        let carrier = graph.nodes.iter().find(|node| !node.traits.is_empty());
        let Some(intrinsics) = &graph.intrinsics else {
            return carrier.map_or(Ok(()), |node| {
                Err(Error::new(
                    Code::UndeclaredIntrinsics,
                    format!("node `{}` carries traits but the graph declares no intrinsics", node.id),
                ))
            });
        };
        if declared.contains_key(intrinsics.name.as_str()) {
            return Err(Error::new(
                Code::ReservedNamespace,
                format!("namespace `{}` is the name of the graph's intrinsics", intrinsics.name),
            ));
        }
        let only = HashMap::from([(intrinsics.name.as_str(), intrinsics)]);
        graph
            .nodes
            .iter()
            .filter(|node| !node.traits.is_empty())
            .try_for_each(|node| {
                let layers = Layers::from([(intrinsics.name.clone(), node.traits.clone())]);
                Self::run_layers(&layers, Some(&node.id), &only)
            })
    }

    /// The first violation among a graph's namespaces, annotations and traits; `index` holds every node id.
    pub fn run(graph: &Graph, index: &Ids<'_>) -> Result<(), Error> {
        let declared = Self::run_declared(graph)?;
        Self::run_intrinsics(graph, &declared)?;
        Self::run_layers(&graph.annotations.graph, None, &declared)?;
        graph.annotations.nodes.iter().try_for_each(|(id, layers)| {
            index.contains_key(id.as_str()).then_some(()).ok_or_else(|| {
                Error::new(
                    Code::UnknownAnnotationNode,
                    format!("annotations name unknown node `{id}`"),
                )
            })?;
            Self::run_layers(layers, Some(id), &declared)
        })
    }
}

#[cfg(test)]
mod tests;
