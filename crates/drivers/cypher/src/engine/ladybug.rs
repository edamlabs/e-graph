//! Ladybug, embedded: schema first, bulk `COPY` from CSV.
//!
//! The calls block the thread they run on: the engine lives in the process.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kernel::model::graph::Graph;
use lbug::{Connection, Database, SystemConfig, Value as Cell};
use port::mode::Mode;
use port::names::Ident;
use port::scope::Scope;

use crate::bank::ladybug::LadybugStatement;
use crate::bank::row::param;
use crate::bank::server;
use crate::bank::typed::Slot;
use crate::engine::bolt;
use crate::error::{Error, Result};
use crate::ingest::counts::Counts;
use crate::ingest::flat::{self, EdgeRow, NodeRow};
use crate::mapping::Mapping;
use crate::model::Engine;
#[cfg(feature = "raw")]
use crate::raw::{self, Cell as Raw, Row as RawRow};

/// The Ladybug provider.
#[derive(Clone)]
pub struct LadybugDriver {
    pub(crate) db: Arc<Database>,
    pub(crate) mapping: Mapping,
    version: String,
}

pub(crate) fn collect(result: lbug::QueryResult<'_>) -> Result<Vec<Vec<Cell>>> {
    result.map(|row| row.map_err(Error::from)).collect()
}

pub(crate) fn cell_text(cell: &Cell) -> Result<String> {
    match cell {
        Cell::String(text) => Ok(text.clone()),
        other => Err(Error::Shape(format!("expected text, got {other:?}"))),
    }
}

fn cell_optional(cell: &Cell) -> Result<Option<String>> {
    match cell {
        Cell::Null(_) => Ok(None),
        other => cell_text(other).map(Some),
    }
}

fn cell_real(cell: &Cell) -> Result<f64> {
    match cell {
        Cell::Double(value) => Ok(*value),
        other => Err(Error::Shape(format!("expected a double, got {other:?}"))),
    }
}

/// A node row of the columns the read statements return.
pub(crate) fn node_row(row: &[Cell]) -> Result<NodeRow> {
    Ok(NodeRow {
        id: cell_text(&row[0])?,
        label: cell_text(&row[1])?,
        name: cell_text(&row[2])?,
        parent: cell_optional(&row[3])?,
        metrics: cell_text(&row[4])?,
        props: cell_optional(&row[5])?,
        source: cell_optional(&row[6])?,
        traits: cell_text(&row[7])?,
    })
}

/// An edge row of the columns the read statements return.
pub(crate) fn edge_row(row: &[Cell]) -> Result<EdgeRow> {
    Ok(EdgeRow {
        from: cell_text(&row[0])?,
        to: cell_text(&row[1])?,
        label: cell_text(&row[2])?,
        weight: cell_real(&row[3])?,
        props: cell_optional(&row[4])?,
    })
}

/// One CSV field: quoted, a quote doubled, nothing at all for an absent value.
fn field(value: Option<&str>) -> String {
    value.map_or_else(String::new, |text| format!("\"{}\"", text.replace('"', "\"\"")))
}

fn needs_serial(values: &[Option<&str>]) -> bool {
    values.iter().flatten().any(|text| text.contains(['\n', '\r']))
}

/// The CSV of node rows, and whether a quoted line break needs the serial reader. Under a scope the key and the scope
/// come first, as the shared tables hold them.
fn node_csv(rows: &[NodeRow], scope: Option<&Scope>) -> (String, bool) {
    rows.iter().fold((String::new(), false), |(mut lines, serial), row| {
        let key = scope.map(|scope| LadybugStatement::key(scope, &row.id));
        let lead = key.as_deref().into_iter().chain(scope.map(Scope::as_str)).map(Some);
        let cells: Vec<Option<&str>> = lead
            .chain([
                Some(row.id.as_str()),
                Some(&row.label),
                Some(&row.name),
                row.parent.as_deref(),
                Some(&row.metrics),
                row.props.as_deref(),
                row.source.as_deref(),
                Some(&row.traits),
            ])
            .collect();
        lines += &cells.iter().copied().map(field).collect::<Vec<_>>().join(",");
        lines.push('\n');
        (lines, serial || needs_serial(&cells))
    })
}

/// The CSV of edge rows: the ends first, as a relationship table takes them.
fn edge_csv(rows: &[EdgeRow], scope: Option<&Scope>) -> Result<(String, bool)> {
    let mut lines = String::new();
    let mut serial = false;
    for row in rows {
        let (from, to) = scope.map_or_else(
            || (row.from.clone(), row.to.clone()),
            |scope| {
                (
                    LadybugStatement::key(scope, &row.from),
                    LadybugStatement::key(scope, &row.to),
                )
            },
        );
        let cells = [
            Some(from.as_str()),
            Some(to.as_str()),
            Some(&row.label),
            row.props.as_deref(),
        ];
        serial |= needs_serial(&cells);
        let [from, to, label, props] = cells.map(field);
        writeln!(lines, "{from},{to},{label},{},{props}", row.weight).map_err(|e| Error::Shape(e.to_string()))?;
    }
    Ok((lines, serial))
}

impl LadybugDriver {
    /// An empty in-memory database.
    ///
    /// # Errors
    /// The engine cannot start, or is another version than the statements were measured against.
    pub fn open(threads: usize, mapping: Mapping) -> Result<Self> {
        let config = SystemConfig::default().max_num_threads(u64::try_from(threads.max(1)).unwrap_or(1));
        let db = Database::in_memory(config)?;
        let version = Self::first_text(&Connection::new(&db)?, &LadybugStatement::Version.text("", 0, false))?;
        bolt::pinned(Engine::Ladybug, &version, server::ladybug::PINNED)?;
        Ok(Self {
            db: Arc::new(db),
            mapping,
            version,
        })
    }

    /// The engine's version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    fn first_text(conn: &Connection<'_>, text: &str) -> Result<String> {
        collect(conn.query(text)?)?
            .into_iter()
            .next()
            .and_then(|row| row.into_iter().next())
            .ok_or_else(|| Error::Shape("no row".to_owned()))
            .and_then(|cell| cell_text(&cell))
    }

    fn csv_path(name: &str) -> PathBuf {
        static LOADS: AtomicUsize = AtomicUsize::new(0);
        let load = LOADS.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("egraph-ladybug-{}-{load}-{name}.csv", std::process::id()))
    }

    /// Writes `lines` to a file and runs the `COPY` the statement makes of its path.
    fn copy(conn: &Connection<'_>, name: &str, lines: &str, statement: impl FnOnce(&str) -> String) -> Result<()> {
        let path = Self::csv_path(name);
        fs::write(&path, lines)?;
        let copied = conn.query(&statement(&path.to_string_lossy()));
        fs::remove_file(&path)?;
        copied.map(drop).map_err(Error::from)
    }

    /// Creates the tables and bulk-copies the graph into them: nodes then edges, one CSV each. Typed, a node table per
    /// label and a relationship table group per type, one table per pair of end labels, each `COPY`ed from its own CSV.
    ///
    /// # Errors
    /// The tables exist, a file cannot be written, the mapping cannot name the graph's labels, or the engine refuses a
    /// statement.
    pub fn load(&self, graph: &Graph) -> Result<()> {
        match self.mapping.mode {
            Mode::Flat => self.load_flat(graph),
            Mode::Typed => self.load_typed(graph),
        }
    }

    fn load_flat(&self, graph: &Graph) -> Result<()> {
        let (nodes, edges) = flat::rows(graph)?;
        let conn = Connection::new(&self.db)?;
        conn.query(&LadybugStatement::NodeTable.text("", 0, false))?;
        conn.query(&LadybugStatement::EdgeTable.text("", 0, false))?;
        let (lines, serial) = node_csv(&nodes, None);
        Self::copy(&conn, "nodes", &lines, |path| {
            LadybugStatement::CopyNodes.text(path, 0, serial)
        })?;
        let (lines, serial) = edge_csv(&edges, None)?;
        Self::copy(&conn, "edges", &lines, |path| {
            LadybugStatement::CopyEdges.text(path, 0, serial)
        })
    }

    fn scoped_rows(conn: &Connection<'_>, text: &str, scope: &Scope) -> Result<Vec<Vec<Cell>>> {
        let mut prepared = conn.prepare(text)?;
        collect(conn.execute(&mut prepared, vec![(param::SCOPE, Cell::String(scope.to_string()))])?)
    }

    /// The pairs of end labels the group of `kind` already holds.
    fn group_pairs(conn: &Connection<'_>, kind: &Ident) -> Result<BTreeSet<(String, String)>> {
        collect(conn.query(&LadybugStatement::ShowGroup.bound(&[(Slot::TypeBare, kind)], "", 0, false))?)?
            .iter()
            .map(|row| Ok((cell_text(&row[0])?, cell_text(&row[1])?)))
            .collect()
    }

    /// The scope's own rows go, then they come: the tables are shared by label with other scopes and with the user's
    /// own, so a table is created only when missing, a relationship group grows by the pairs it lacks, and the delete
    /// is by the `scope` column. A table of the same name with another shape is the user's: `COPY` refuses it.
    fn load_typed(&self, graph: &Graph) -> Result<()> {
        let scope = self.mapping.scope()?;
        let plan = self.mapping.plan(graph)?;
        let conn = Connection::new(&self.db)?;
        conn.query(&LadybugStatement::MarkerTable.text("", 0, false))?;
        for group in &plan.nodes {
            conn.query(&LadybugStatement::NodeTableTyped.bound(&[(Slot::Label, &group.label)], "", 0, false))?;
        }
        let kinds: BTreeMap<&Ident, Vec<(&Ident, &Ident)>> =
            plan.edges.iter().fold(BTreeMap::new(), |mut kinds, group| {
                kinds.entry(&group.kind).or_default().push((&group.from, &group.to));
                kinds
            });
        for (kind, pairs) in &kinds {
            conn.query(&LadybugStatement::group(kind, pairs))?;
            let held = Self::group_pairs(&conn, kind)?;
            for (from, to) in pairs
                .iter()
                .filter(|(from, to)| !held.contains(&(from.to_string(), to.to_string())))
            {
                conn.query(&LadybugStatement::AddPair.bound(
                    &[(Slot::Type, kind), (Slot::From, from), (Slot::To, to)],
                    "",
                    0,
                    false,
                ))?;
            }
        }
        Self::scoped_rows(&conn, &LadybugStatement::ClearScopeEdges.text("", 0, false), scope)?;
        Self::scoped_rows(&conn, &LadybugStatement::ClearScopeNodes.text("", 0, false), scope)?;
        for group in &plan.nodes {
            let (lines, serial) = node_csv(&group.rows, Some(scope));
            Self::copy(&conn, group.label.as_str(), &lines, |path| {
                LadybugStatement::CopyNodesTyped.bound(&[(Slot::Label, &group.label)], path, 0, serial)
            })?;
        }
        for group in &plan.edges {
            let (lines, serial) = edge_csv(&group.rows, Some(scope))?;
            let slots = [
                (Slot::Type, &group.kind),
                (Slot::FromBare, &group.from),
                (Slot::ToBare, &group.to),
            ];
            Self::copy(&conn, group.kind.as_str(), &lines, |path| {
                LadybugStatement::CopyEdgesTyped.bound(&slots, path, 0, serial)
            })?;
        }
        Self::scoped_rows(&conn, &LadybugStatement::RegisterScope.text("", 0, false), scope).map(drop)
    }

    /// The same database, another scope.
    #[must_use]
    pub fn scoped(&self, scope: Scope) -> Self {
        Self {
            mapping: Mapping {
                scope: Some(scope),
                ..self.mapping.clone()
            },
            ..self.clone()
        }
    }

    /// A statement of the user's own, its first column read as text.
    ///
    /// # Errors
    /// The engine refuses it, or a first cell is not text.
    #[cfg(feature = "raw")]
    pub fn query(&self, text: &str) -> Result<BTreeSet<String>> {
        let conn = Connection::new(&self.db)?;
        collect(conn.query(text)?)?
            .iter()
            .filter_map(|row| row.first())
            .map(cell_text)
            .collect()
    }

    /// A statement of the user's own after the ones it needs first, on one connection, its rows typed by column name:
    /// a setting such as the depth of a traversal belongs to the connection that asks for it.
    ///
    /// # Errors
    /// The engine refuses a statement, or a cell is not null, an integer, a double or text.
    #[cfg(feature = "raw")]
    pub fn raw(&self, before: &[&str], text: &str, params: &[(&str, Raw)]) -> Result<Vec<RawRow>> {
        let conn = Connection::new(&self.db)?;
        for statement in before {
            conn.query(statement)?;
        }
        let mut prepared = conn.prepare(text)?;
        raw::lbug_rows(conn.execute(
            &mut prepared,
            params.iter().map(|(key, cell)| (*key, raw::lbug_param(cell))).collect(),
        )?)
    }

    /// The graph the database holds.
    ///
    /// # Errors
    /// The engine refuses a statement, or a cell is not what the driver wrote.
    pub fn read(&self) -> Result<Graph> {
        let conn = Connection::new(&self.db)?;
        let (nodes, edges) = match self.mapping.mode {
            Mode::Flat => (
                collect(conn.query(&LadybugStatement::ReadNodes.text("", 0, false))?)?,
                collect(conn.query(&LadybugStatement::ReadEdges.text("", 0, false))?)?,
            ),
            Mode::Typed => (
                Self::scoped_rows(
                    &conn,
                    &LadybugStatement::ReadNodesScoped.text("", 0, false),
                    self.mapping.scope()?,
                )?,
                Self::scoped_rows(
                    &conn,
                    &LadybugStatement::ReadEdgesScoped.text("", 0, false),
                    self.mapping.scope()?,
                )?,
            ),
        };
        let nodes = nodes.iter().map(|row| node_row(row)).collect::<Result<_>>()?;
        let edges = edges.iter().map(|row| edge_row(row)).collect::<Result<_>>()?;
        flat::graph(nodes, edges)
    }

    fn count(conn: &Connection<'_>, text: &str, scope: &Scope) -> Result<u64> {
        match Self::scoped_rows(conn, text, scope)?.first().map(Vec::as_slice) {
            Some([Cell::Int64(count)]) => u64::try_from(*count).map_err(|_| Error::Shape(format!("count {count}"))),
            other => Err(Error::Shape(format!("a count: {other:?}"))),
        }
    }

    /// How many nodes of each label and edges of each type `like` names the scope holds.
    ///
    /// # Errors
    /// The mapping has no scope, or the engine refuses a statement.
    pub fn counts(&self, like: &Counts) -> Result<Counts> {
        let scope = self.mapping.scope()?;
        let conn = Connection::new(&self.db)?;
        Ok(Counts {
            nodes: like
                .nodes
                .keys()
                .map(|label| {
                    let text = LadybugStatement::CountLabel.bound(&[(Slot::Label, label)], "", 0, false);
                    Self::count(&conn, &text, scope).map(|count| (label.clone(), count))
                })
                .collect::<Result<_>>()?,
            edges: like
                .edges
                .keys()
                .map(|kind| {
                    let text = LadybugStatement::CountType.bound(&[(Slot::Type, kind)], "", 0, false);
                    Self::count(&conn, &text, scope).map(|count| (kind.clone(), count))
                })
                .collect::<Result<_>>()?,
        })
    }

    /// The pairs of ids joined by an edge of a type between nodes of two labels, as the document names them.
    ///
    /// # Errors
    /// The mapping is flat, a label has no name, or the engine refuses the statement.
    pub fn linked(&self, from: &str, kind: &str, to: &str) -> Result<BTreeSet<(String, String)>> {
        let conn = Connection::new(&self.db)?;
        let text = self
            .mapping
            .linked(&LadybugStatement::LinkedScoped.text("", 0, false), from, kind, to)?;
        Self::scoped_rows(&conn, &text, self.mapping.scope()?)?
            .iter()
            .map(|row| Ok((cell_text(&row[0])?, cell_text(&row[1])?)))
            .collect()
    }
}

#[cfg(test)]
mod tests;
