//! Ladybug reads in process, by primary key where the question names ids.
//!
//! A table is shared by every scope, so each statement is held to its scope by the key (`scope:id`) or the `scope`
//! column. A label or type with no table is a question with no answer, not a failure, as on the servers.

use std::collections::BTreeSet;

use egraph_core::model::graph::{Edge, Node};
use egraph_naming::Ident;
use egraph_naming::retrieve::{Answer, Direction, Path, Retrieve};
use lbug::{Connection, LogicalType, Value as Cell};

use crate::bank::ladybug::LadybugStatement;
use crate::bank::row::param;
use crate::bank::typed::{Slot, bind_rel};
use crate::error::{Error, Result};
use crate::ladybug::{LadybugDriver, cell_text, collect, edge_row, node_row};
use crate::mapping::Mapping;
use crate::retrieve::{Reader, answer};

const KEYS: &str = "keys";

impl LadybugDriver {
    fn keys(&self, ids: &[String]) -> Result<Cell> {
        let scope = self.mapping.scope()?;
        Ok(Cell::List(
            LogicalType::String,
            ids.iter()
                .map(|id| Cell::String(LadybugStatement::key(scope, id)))
                .collect(),
        ))
    }

    fn scope_cell(&self) -> Result<Cell> {
        Ok(Cell::String(self.mapping.scope()?.to_string()))
    }

    fn rows(&self, text: &str, params: Vec<(&str, Cell)>) -> Result<Vec<Vec<Cell>>> {
        let conn = Connection::new(&self.db)?;
        let mut prepared = conn.prepare(text)?;
        collect(conn.execute(&mut prepared, params)?)
    }

    /// Whether every name is a table of the store: a statement naming one that is not is refused by the engine.
    fn holds(&self, names: &[&Ident]) -> Result<bool> {
        let held: BTreeSet<String> = self
            .rows(LadybugStatement::Tables.text("", 0, false).as_str(), Vec::new())?
            .iter()
            .map(|row| cell_text(&row[0]))
            .collect::<Result<_>>()?;
        Ok(names.iter().all(|name| held.contains(name.as_str())))
    }

    /// The answer to a retrieval request, read inside the scope.
    ///
    /// # Errors
    /// The mapping is flat or has no scope, a label or type has no name, or the engine refuses a statement.
    pub async fn retrieve(&self, request: &Retrieve) -> Result<Answer> {
        answer(self, request).await
    }
}

#[allow(
    clippy::unused_async_trait_impl,
    reason = "the reader is async for the servers; Ladybug answers in process"
)]
impl Reader for LadybugDriver {
    fn mapping(&self) -> &Mapping {
        &self.mapping
    }

    async fn nodes(&self, ids: &[String]) -> Result<Vec<Node>> {
        self.rows(
            &LadybugStatement::NodesOfScoped.text("", 0, false),
            vec![(KEYS, self.keys(ids)?)],
        )?
        .iter()
        .map(|row| node_row(row)?.into_node())
        .collect()
    }

    async fn edges(&self, ids: &[String]) -> Result<Vec<Edge>> {
        self.rows(
            &LadybugStatement::EdgesAmongScoped.text("", 0, false),
            vec![(KEYS, self.keys(ids)?)],
        )?
        .iter()
        .map(|row| edge_row(row)?.into_edge())
        .collect()
    }

    async fn hops(
        &self,
        ids: &[String],
        direction: Direction,
        kind: Option<&Ident>,
    ) -> Result<BTreeSet<(String, String)>> {
        let statement = match direction {
            Direction::Out => LadybugStatement::HopOutScoped,
            Direction::In => LadybugStatement::HopInScoped,
            Direction::Both => LadybugStatement::HopBothScoped,
        };
        if !self.holds(&kind.into_iter().collect::<Vec<_>>())? {
            return Ok(BTreeSet::new());
        }
        self.rows(
            &bind_rel(&statement.text("", 0, false), kind),
            vec![(KEYS, self.keys(ids)?), (param::SCOPE, self.scope_cell()?)],
        )?
        .iter()
        .map(|row| Ok((cell_text(&row[0])?, cell_text(&row[1])?)))
        .collect()
    }

    async fn linked(
        &self,
        from: &Ident,
        kind: &Ident,
        to: &Ident,
        name: Option<&str>,
    ) -> Result<BTreeSet<(String, String)>> {
        if !self.holds(&[from, kind, to])? {
            return Ok(BTreeSet::new());
        }
        let (statement, named) = match name {
            Some(name) => (
                LadybugStatement::LinkedNamedScoped,
                vec![(param::NAME, Cell::String(name.to_owned()))],
            ),
            None => (LadybugStatement::LinkedScoped, Vec::new()),
        };
        let text = statement.bound(&[(Slot::From, from), (Slot::Type, kind), (Slot::To, to)], "", 0, false);
        self.rows(&text, [vec![(param::SCOPE, self.scope_cell()?)], named].concat())?
            .iter()
            .map(|row| Ok((cell_text(&row[0])?, cell_text(&row[1])?)))
            .collect()
    }

    async fn path(&self, from: &str, to: &str) -> Result<Option<Path>> {
        let scope = self.mapping.scope()?;
        let conn = Connection::new(&self.db)?;
        let run = |text: &str, params: Vec<(&str, Cell)>| -> Result<Vec<Vec<Cell>>> {
            let mut prepared = conn.prepare(text)?;
            collect(conn.execute(&mut prepared, params)?)
        };
        // ### A traversal reaches no deeper than the engine's depth limit, 30 by default: the most a shortest path can take is the nodes held.
        let counted = run(
            &LadybugStatement::CountScoped.text("", 0, false),
            vec![(param::SCOPE, self.scope_cell()?)],
        )?;
        let depth = match counted.first().map(Vec::as_slice) {
            Some([Cell::Int64(count)]) => usize::try_from(*count).unwrap_or(1).max(1),
            other => return Err(Error::Shape(format!("node count: {other:?}"))),
        };
        conn.query(&LadybugStatement::MaxDepth.text("", depth, false))?;
        let rows = run(
            &LadybugStatement::PathTyped.text("", depth, false),
            vec![
                (param::FROM, Cell::String(LadybugStatement::key(scope, from))),
                (param::TO, Cell::String(LadybugStatement::key(scope, to))),
            ],
        )?;
        match rows.first().map(Vec::as_slice) {
            Some([Cell::List(_, ids)]) => Ok(Path::new(ids.iter().map(cell_text).collect::<Result<_>>()?)),
            Some(other) => Err(Error::Shape(format!("a path: {other:?}"))),
            None => Ok(None),
        }
    }
}
