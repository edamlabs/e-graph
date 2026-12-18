//! Ladybug, embedded: schema first, bulk `COPY` from CSV, the recursive-relationship traversals.
//!
//! The calls block the thread they run on: the engine lives in the process.

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use egraph_core::model::graph::Graph;
use lbug::{Connection, Database, SystemConfig, Value as Cell};

use crate::bank::ladybug::LadybugStatement;
use crate::bank::row::param;
use crate::bank::server;
use crate::bolt;
use crate::error::{Error, Result};
use crate::flat::{self, EdgeRow, NodeRow};
use crate::model::{Algorithm, Engine, Output, Params, Run, Value};

/// The Ladybug provider.
pub struct LadybugDriver {
    db: Database,
    version: String,
}

fn collect(result: lbug::QueryResult<'_>) -> Result<Vec<Vec<Cell>>> {
    result.map(|row| row.map_err(Error::from)).collect()
}

fn cell_text(cell: &Cell) -> Result<String> {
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

#[allow(clippy::cast_precision_loss, reason = "a distance is far under 2^53")]
fn cell_value(cell: &Cell, real: bool) -> Result<Value> {
    match (cell, real) {
        (Cell::Int64(value), false) => Ok(Value::Int(*value)),
        (Cell::Int64(value), true) => Ok(Value::Real(*value as f64)),
        (Cell::Double(value), true) => Ok(Value::Real(*value)),
        (other, _) => Err(Error::Shape(format!("expected a number, got {other:?}"))),
    }
}

/// One CSV field: quoted, a quote doubled, nothing at all for an absent value.
fn field(value: Option<&str>) -> String {
    value.map_or_else(String::new, |text| format!("\"{}\"", text.replace('"', "\"\"")))
}

fn needs_serial(values: &[Option<&str>]) -> bool {
    values.iter().flatten().any(|text| text.contains(['\n', '\r']))
}

impl LadybugDriver {
    /// An empty in-memory database.
    ///
    /// # Errors
    /// The engine cannot start, or is another version than the statements were measured against.
    pub fn open(threads: usize) -> Result<Self> {
        let config = SystemConfig::default().max_num_threads(u64::try_from(threads.max(1)).unwrap_or(1));
        let db = Database::in_memory(config)?;
        let version = Self::first_text(&Connection::new(&db)?, &LadybugStatement::Version.text("", 0, false))?;
        bolt::pinned(Engine::Ladybug, &version, server::ladybug::PINNED)?;
        Ok(Self { db, version })
    }

    /// The engine's version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Whether the engine runs the algorithm without its `algo` extension, which this build cannot load.
    #[must_use]
    pub const fn supports(algorithm: Algorithm) -> bool {
        matches!(algorithm, Algorithm::Bfs | Algorithm::Sssp)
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

    fn copy(conn: &Connection<'_>, statement: LadybugStatement, lines: &str, serial: bool) -> Result<()> {
        let path = Self::csv_path(&format!("{statement:?}"));
        fs::write(&path, lines)?;
        let copied = conn.query(&statement.text(&path.to_string_lossy(), 0, serial));
        fs::remove_file(&path)?;
        copied.map(drop).map_err(Error::from)
    }

    /// Creates the tables and bulk-copies the graph into them: nodes then edges, one CSV each.
    ///
    /// # Errors
    /// The tables exist, a file cannot be written, or the engine refuses a statement.
    pub fn load(&self, graph: &Graph) -> Result<()> {
        let (nodes, edges) = flat::rows(graph)?;
        let conn = Connection::new(&self.db)?;
        conn.query(&LadybugStatement::NodeTable.text("", 0, false))?;
        conn.query(&LadybugStatement::EdgeTable.text("", 0, false))?;
        let mut lines = String::new();
        let mut serial = false;
        for row in &nodes {
            let cells = [
                Some(row.id.as_str()),
                Some(&row.label),
                Some(&row.name),
                row.parent.as_deref(),
                Some(&row.metrics),
                row.props.as_deref(),
                row.source.as_deref(),
                Some(&row.traits),
            ];
            serial |= needs_serial(&cells);
            lines += &cells.map(field).join(",");
            lines.push('\n');
        }
        Self::copy(&conn, LadybugStatement::CopyNodes, &lines, serial)?;
        let mut lines = String::new();
        let mut serial = false;
        for row in &edges {
            let cells = [
                Some(row.from.as_str()),
                Some(&row.to),
                Some(&row.label),
                row.props.as_deref(),
            ];
            serial |= needs_serial(&cells);
            let [from, to, label, props] = cells.map(field);
            writeln!(lines, "{from},{to},{label},{},{props}", row.weight).map_err(|e| Error::Shape(e.to_string()))?;
        }
        Self::copy(&conn, LadybugStatement::CopyEdges, &lines, serial)
    }

    /// The graph the database holds.
    ///
    /// # Errors
    /// The engine refuses a statement, or a cell is not what the driver wrote.
    pub fn read(&self) -> Result<Graph> {
        let conn = Connection::new(&self.db)?;
        let nodes = collect(conn.query(&LadybugStatement::ReadNodes.text("", 0, false))?)?
            .into_iter()
            .map(|row| -> Result<NodeRow> {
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
            })
            .collect::<Result<_>>()?;
        let edges = collect(conn.query(&LadybugStatement::ReadEdges.text("", 0, false))?)?
            .into_iter()
            .map(|row| -> Result<EdgeRow> {
                Ok(EdgeRow {
                    from: cell_text(&row[0])?,
                    to: cell_text(&row[1])?,
                    label: cell_text(&row[2])?,
                    weight: cell_real(&row[3])?,
                    props: cell_optional(&row[4])?,
                })
            })
            .collect::<Result<_>>()?;
        flat::graph(nodes, edges)
    }

    /// Runs a traversal from the source on the store itself.
    ///
    /// # Errors
    /// The algorithm is one only the `algo` extension has, the source is missing, or the engine refuses the statement.
    pub fn run(&self, algorithm: Algorithm, params: &Params) -> Result<Run> {
        let statement = match algorithm {
            Algorithm::Bfs => LadybugStatement::Bfs,
            Algorithm::Sssp => LadybugStatement::Sssp,
            _ => {
                return Err(Error::Unsupported {
                    engine: Engine::Ladybug,
                    algorithm,
                    reason: "its `algo` extension needs libnetworkit and libarrow beside it and does not load into the embedded crate",
                });
            }
        };
        let source = params.source.clone().ok_or(Error::Source { algorithm })?;
        let conn = Connection::new(&self.db)?;
        let nodes = match collect(conn.query(&LadybugStatement::Count.text("", 0, false))?)?
            .first()
            .map(Vec::as_slice)
        {
            Some([Cell::Int64(count)]) => usize::try_from(*count).unwrap_or(1),
            other => return Err(Error::Shape(format!("node count: {other:?}"))),
        };
        let depth = nodes.max(1);
        conn.query(&LadybugStatement::MaxDepth.text("", depth, false))?;
        let mut prepared = conn.prepare(&statement.text("", depth, false))?;
        let started = Instant::now();
        let rows = collect(conn.execute(&mut prepared, vec![(param::SOURCE, Cell::String(source.clone()))])?)?;
        let mut output: Output = rows
            .iter()
            .map(|row| Ok((cell_text(&row[0])?, cell_value(&row[1], algorithm.real())?)))
            .collect::<Result<_>>()?;
        let elapsed = started.elapsed();
        output.insert(
            source,
            if algorithm.real() {
                Value::Real(0.0)
            } else {
                Value::Int(0)
            },
        );
        Ok(Run {
            output,
            project: Duration::ZERO,
            algorithm: elapsed,
        })
    }
}
