//! A statement of the caller's own and the typed rows it returns: how the bench runs on the stores what a driver never
//! does. Behind the `raw` feature, so no user of the driver meets it.

use std::collections::BTreeMap;
use std::fmt;

use lbug::{QueryResult, Value as Lbug};
use neo4rs::{BoltString, BoltType};
use serde::de::{self, Deserialize, Deserializer, Visitor};

use crate::error::{Error, Result};

/// One value of a row or of a parameter: what the three engines share of their types.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
}

/// A row by column name.
pub type Row = BTreeMap<String, Cell>;

struct CellVisitor;

impl Visitor<'_> for CellVisitor {
    type Value = Cell;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("null, an integer, a float or text")
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Cell, E> {
        Ok(Cell::Null)
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Cell, E> {
        Ok(Cell::Null)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<Cell, E> {
        Ok(Cell::Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<Cell, E> {
        i64::try_from(value)
            .map(Cell::Int)
            .map_err(|_| E::custom("an integer past i64"))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> std::result::Result<Cell, E> {
        Ok(Cell::Real(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<Cell, E> {
        Ok(Cell::Text(value.to_owned()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> std::result::Result<Cell, E> {
        Ok(Cell::Text(value))
    }
}

impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        deserializer.deserialize_any(CellVisitor)
    }
}

/// A parameter as Bolt carries it.
pub(crate) fn bolt_param(cell: &Cell) -> BoltType {
    match cell {
        Cell::Null => BoltType::Null(neo4rs::BoltNull),
        Cell::Int(value) => BoltType::from(*value),
        Cell::Real(value) => BoltType::from(*value),
        Cell::Text(value) => BoltType::String(BoltString::new(value)),
    }
}

/// A row Bolt returned, by column name.
pub(crate) fn bolt_row(row: &neo4rs::Row) -> Result<Row> {
    Ok(row.to_strict::<Row>()?)
}

/// A parameter as Ladybug takes it.
pub(crate) fn lbug_param(cell: &Cell) -> Lbug {
    match cell {
        Cell::Null => Lbug::Null(lbug::LogicalType::String),
        Cell::Int(value) => Lbug::Int64(*value),
        Cell::Real(value) => Lbug::Double(*value),
        Cell::Text(value) => Lbug::String(value.clone()),
    }
}

fn lbug_cell(value: Lbug) -> Result<Cell> {
    match value {
        Lbug::Null(_) => Ok(Cell::Null),
        Lbug::Int64(value) => Ok(Cell::Int(value)),
        Lbug::Double(value) => Ok(Cell::Real(value)),
        Lbug::String(value) => Ok(Cell::Text(value)),
        other => Err(Error::Shape(format!("a cell of null, int, double or text: {other:?}"))),
    }
}

/// The rows Ladybug returned, by column name.
pub(crate) fn lbug_rows(result: QueryResult<'_>) -> Result<Vec<Row>> {
    let columns = result.get_column_names();
    result
        .map(|row| {
            columns
                .iter()
                .cloned()
                .zip(row?)
                .map(|(name, value)| lbug_cell(value).map(|cell| (name, cell)))
                .collect()
        })
        .collect()
}
