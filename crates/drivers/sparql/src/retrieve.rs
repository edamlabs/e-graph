//! The five retrieval questions over a typed, scoped ingest, answered by SPARQL 1.1 and checked, in the tests, against
//! the graph in process.
//!
//! What a store does natively and what the client does:
//!
//! - **lookup, neighbours, pattern**: one SELECT each, native. A type is a predicate (`<base>IMPORTS`), a label a class,
//!   both named by the mapping; the one value that is text, a name, is a string literal escaped by [`bank::literal`].
//! - **path**: SPARQL 1.1 property paths answer *whether* a node reaches another (`eg:link+`), never *how far*. The
//!   store says reachable or not in one SELECT; the shortest path itself is a breadth-first search the client drives,
//!   one SELECT per level over the frontier, the store being the neighbour oracle.
//! - **subgraph**: the same frontier loop for the nodes, then one SELECT for their rows and one for the edges among them.
//!
//! Every statement reads the scope's named graph (`FROM <graph>`), nothing else.

pub mod decode;

use std::collections::{BTreeSet, HashMap, HashSet};

use kernel::model::graph::{Edge, Node};
use port::mode::Mode;
use port::retrieve::{Answer, Direction, Path, Retrieve};

use crate::bank::{self, ENDS, NAME, Statement, VIA};
use crate::error::{Error, Result};
use crate::mapping::Mapping;
use crate::retrieve::decode::{edge_of, node_of, text};
use crate::store::{Row, Triplestore};

/// The node IRIs sent in one statement. Measured on Oxigraph over SNB SF0.1: a `VALUES` of 1 000 IRIs answers a node
/// lookup in 7 ms and one of 2 000 in 17 s (the join changes plan), so a statement stays well under the step.
const CHUNK: usize = 500;

/// The statements' target and names: the store, the scope's graph, the mapping.
struct Scoped<'a> {
    store: &'a dyn Triplestore,
    mapping: &'a Mapping,
    dataset: String,
}

fn iris(ids: &[String]) -> String {
    ids.iter()
        .map(|id| format!("<{}>", bank::node_iri(id)))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Scoped<'_> {
    fn select(&self, statement: &str) -> Result<Vec<Row>> {
        self.store.select(statement)
    }

    fn nodes(&self, ids: &[String]) -> Result<Vec<Node>> {
        ids.chunks(CHUNK)
            .map(|chunk| {
                self.select(&Statement::NodesOf.render_in(&iris(chunk), Some(&self.dataset)))?
                    .iter()
                    .map(node_of)
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()
            .map(|chunks| chunks.concat())
    }

    /// The edges whose two ends are among `ids`: every edge out of them, the ones that leave the set dropped here.
    fn edges(&self, ids: &[String]) -> Result<Vec<Edge>> {
        let inside: HashSet<&str> = ids.iter().map(String::as_str).collect();
        ids.chunks(CHUNK)
            .map(|chunk| {
                self.select(&Statement::EdgesFrom.render_in(&iris(chunk), Some(&self.dataset)))?
                    .iter()
                    .map(edge_of)
                    .filter(|edge| edge.as_ref().map_or(true, |edge| inside.contains(edge.to.as_str())))
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()
            .map(|chunks| chunks.concat())
    }

    /// `(from, to)` one step from `ids` in `direction`, along `kind`'s predicate or any edge.
    fn hops(&self, ids: &[String], direction: Direction, kind: Option<&str>) -> Result<BTreeSet<(String, String)>> {
        let statement = match direction {
            Direction::Out => Statement::HopOut,
            Direction::In => Statement::HopIn,
            Direction::Both => Statement::HopBoth,
        };
        let via = kind.map_or_else(
            || Ok(format!("eg:{}", bank::Term::Link.local())),
            |kind| self.mapping.predicate(kind).map(|iri| format!("<{iri}>")),
        )?;
        ids.chunks(CHUNK)
            .map(|chunk| {
                self.select(
                    &statement
                        .render_in(&iris(chunk), Some(&self.dataset))
                        .replace(VIA, &via),
                )?
                .iter()
                .map(|row| Ok((text(row, "from")?.to_owned(), text(row, "id")?.to_owned())))
                .collect::<Result<BTreeSet<_>>>()
            })
            .collect::<Result<Vec<_>>>()
            .map(|chunks| chunks.into_iter().flatten().collect())
    }

    fn linked(&self, from: &str, kind: &str, to: &str, name: Option<&str>) -> Result<BTreeSet<(String, String)>> {
        let (from, kind, to) = (
            self.mapping.class(from)?,
            self.mapping.predicate(kind)?,
            self.mapping.class(to)?,
        );
        let statement = match name {
            Some(name) => Statement::LinkedNamed
                .render_in("", Some(&self.dataset))
                .replace(NAME, &bank::literal(name)),
            None => Statement::Linked.render_in("", Some(&self.dataset)),
        };
        self.select(
            &statement
                .replace("{from}", &from)
                .replace("{kind}", &kind)
                .replace("{to}", &to),
        )?
        .iter()
        .map(|row| Ok((text(row, "from")?.to_owned(), text(row, "to")?.to_owned())))
        .collect()
    }

    /// Whether `to` is reachable from `from` at all: one property-path SELECT, however far.
    fn reachable(&self, from: &str, to: &str) -> Result<bool> {
        let statement = Statement::Reachable
            .render_in(&format!("<{}>", bank::node_iri(from)), Some(&self.dataset))
            .replace(ENDS, &format!("<{}>", bank::node_iri(to)));
        Ok(!self.select(&statement)?.is_empty())
    }

    /// The shortest path, breadth first by level, each level one SELECT per chunk of the frontier. The store has
    /// already said it exists, so the search ends at the target.
    fn path(&self, from: &str, to: &str) -> Result<Option<Path>> {
        if !self.reachable(from, to)? {
            return Ok(None);
        }
        let mut parent: HashMap<String, String> = HashMap::new();
        let mut frontier = vec![from.to_owned()];
        while !frontier.is_empty() && !parent.contains_key(to) {
            let mut next = Vec::new();
            for (at, reached) in self.hops(&frontier, Direction::Out, None)? {
                if reached != from && !parent.contains_key(&reached) {
                    parent.insert(reached.clone(), at);
                    next.push(reached);
                }
            }
            frontier = next;
        }
        let mut ids = vec![to.to_owned()];
        while let Some(before) = ids.last().and_then(|id| parent.get(id)) {
            ids.push(before.clone());
        }
        ids.reverse();
        Ok((ids.first().map(String::as_str) == Some(from))
            .then(|| Path::new(ids))
            .flatten())
    }

    fn subgraph(&self, id: &str, hops: u8, direction: Direction) -> Result<Answer> {
        let mut seen: BTreeSet<String> = self.nodes(&[id.to_owned()])?.into_iter().map(|node| node.id).collect();
        let mut frontier: Vec<String> = seen.iter().cloned().collect();
        for _ in 0..hops {
            frontier = self
                .hops(&frontier, direction, None)?
                .into_iter()
                .map(|(_, to)| to)
                .filter(|to| seen.insert(to.clone()))
                .collect();
        }
        let ids: Vec<String> = seen.into_iter().collect();
        Ok(Answer::subgraph(self.nodes(&ids)?, self.edges(&ids)?))
    }
}

/// The answer to `request`, read from the named graph of the mapping's scope.
///
/// # Errors
/// The mapping is flat or has no scope, a label or type has no name, or the store failed a statement.
pub fn retrieve(store: &dyn Triplestore, mapping: &Mapping, request: &Retrieve) -> Result<Answer> {
    (mapping.mode == Mode::Typed)
        .then_some(())
        .ok_or_else(|| Error::Unsupported("the flat mapping has no classes or predicates to ask for".into()))?;
    let reader = Scoped {
        store,
        mapping,
        dataset: mapping.graph()?.ok_or(Error::NoScope)?,
    };
    match request {
        Retrieve::Lookup { id } => Ok(Answer::Node(reader.nodes(std::slice::from_ref(id))?.into_iter().next())),
        Retrieve::Neighbours { id, direction, kind } => Ok(Answer::Ids(
            reader
                .hops(std::slice::from_ref(id), *direction, kind.as_deref())?
                .into_iter()
                .map(|(_, to)| to)
                .collect(),
        )),
        Retrieve::Pattern { from, kind, to, name } => {
            Ok(Answer::Pairs(reader.linked(from, kind, to, name.as_deref())?))
        }
        Retrieve::Path { from, to } if from == to => Ok(Answer::Path(
            reader
                .nodes(std::slice::from_ref(from))?
                .first()
                .and_then(|node| Path::new(vec![node.id.clone()])),
        )),
        Retrieve::Path { from, to } => Ok(Answer::Path(reader.path(from, to)?)),
        Retrieve::Subgraph { id, hops, direction } => reader.subgraph(id, hops.get(), *direction),
    }
}

#[cfg(test)]
mod tests;
