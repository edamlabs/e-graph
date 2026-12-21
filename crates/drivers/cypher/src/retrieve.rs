//! The five retrieval questions, composed once over what each engine reads.
//!
//! An engine says how to read a node, the nodes and edges among some ids, one hop out of some ids, a labelled pattern
//! and a shortest path ([`Reader`]); the questions are built from those, so Neo4j, Memgraph and Ladybug answer the
//! same request the same way and differ only in the statement each bank holds. Everything is read inside the mapping's
//! scope, and labels and types reach a statement only as [`port::names::Ident`]s the mapping made.

pub mod bolt;
pub mod ladybug;

use std::collections::BTreeSet;

use kernel::model::graph::{Edge, Node};
use port::mode::Mode;
use port::names::Ident;
use port::retrieve::{Answer, Direction, Path, Retrieve};

use crate::error::{Error, Result};
use crate::mapping::Mapping;

/// What an engine reads inside one scope; the questions are composed from these.
#[allow(async_fn_in_trait, reason = "crate-internal: no caller needs the futures to be Send")]
pub trait Reader {
    /// The mapping every name and the scope come from.
    fn mapping(&self) -> &Mapping;

    /// The nodes of these ids the scope holds.
    async fn nodes(&self, ids: &[String]) -> Result<Vec<Node>>;

    /// The edges whose two ends are both among these ids.
    async fn edges(&self, ids: &[String]) -> Result<Vec<Edge>>;

    /// `(from, to)` for every edge one step from an id in `direction`, over edges of `kind` when given.
    async fn hops(
        &self,
        ids: &[String],
        direction: Direction,
        kind: Option<&Ident>,
    ) -> Result<BTreeSet<(String, String)>>;

    /// The id pairs `kind` joins from a `from` node to a `to` node, the `to` node named `name` when given.
    async fn linked(
        &self,
        from: &Ident,
        kind: &Ident,
        to: &Ident,
        name: Option<&str>,
    ) -> Result<BTreeSet<(String, String)>>;

    /// A shortest path from `from` to `to`, both distinct ids; none when `to` is out of reach.
    async fn path(&self, from: &str, to: &str) -> Result<Option<Path>>;
}

/// The answer to `request` read through `reader`.
///
/// # Errors
/// The mapping is flat or has no scope, a label or type has no name, or the engine refuses a statement.
pub async fn answer<R: Reader>(reader: &R, request: &Retrieve) -> Result<Answer> {
    let mapping = reader.mapping();
    (mapping.mode == Mode::Typed).then_some(()).ok_or(Error::Flat)?;
    mapping.scope()?;
    let one = |id: &str| [id.to_owned()];
    match request {
        Retrieve::Lookup { id } => Ok(Answer::Node(reader.nodes(&one(id)).await?.into_iter().next())),
        Retrieve::Neighbours { id, direction, kind } => {
            let kind = kind.as_deref().map(|kind| mapping.edge(kind)).transpose()?;
            let pairs = reader.hops(&one(id), *direction, kind.as_ref()).await?;
            Ok(Answer::Ids(pairs.into_iter().map(|(_, to)| to).collect()))
        }
        Retrieve::Pattern { from, kind, to, name } => Ok(Answer::Pairs(
            reader
                .linked(
                    &mapping.node(from)?,
                    &mapping.edge(kind)?,
                    &mapping.node(to)?,
                    name.as_deref(),
                )
                .await?,
        )),
        Retrieve::Path { from, to } => answer_path(reader, from, to).await,
        Retrieve::Subgraph { id, hops, direction } => {
            let mut seen: BTreeSet<String> = reader.nodes(&one(id)).await?.into_iter().map(|node| node.id).collect();
            let mut frontier: Vec<String> = seen.iter().cloned().collect();
            for _ in 0..hops.get() {
                let reached = reader.hops(&frontier, *direction, None).await?;
                frontier = reached
                    .into_iter()
                    .map(|(_, to)| to)
                    .filter(|to| seen.insert(to.clone()))
                    .collect();
            }
            let ids: Vec<String> = seen.into_iter().collect();
            Ok(Answer::subgraph(reader.nodes(&ids).await?, reader.edges(&ids).await?))
        }
    }
}

/// A node is at distance zero from itself: the engines refuse a path from a node to itself, so that case is here.
async fn answer_path<R: Reader>(reader: &R, from: &str, to: &str) -> Result<Answer> {
    if from == to {
        let held = reader.nodes(&[from.to_owned()]).await?;
        return Ok(Answer::Path(
            held.first().and_then(|node| Path::new(vec![node.id.clone()])),
        ));
    }
    Ok(Answer::Path(reader.path(from, to).await?))
}

#[cfg(test)]
mod tests;
