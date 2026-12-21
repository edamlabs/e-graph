//! The five questions as Python asks them, turned into [`Retrieve`]s.

use port::retrieve::{Direction, Hops, Retrieve};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// The way an edge is followed, by its word: `out`, `in` or `both`.
///
/// # Errors
/// Another word.
pub fn direction(word: &str) -> PyResult<Direction> {
    match word {
        "out" => Ok(Direction::Out),
        "in" => Ok(Direction::In),
        "both" => Ok(Direction::Both),
        other => Err(PyValueError::new_err(format!(
            "`{other}` is not a direction: out, in or both"
        ))),
    }
}

/// How far a subgraph reaches.
///
/// # Errors
/// Zero, or past [`Hops::MAX`].
pub fn hops(count: u8) -> PyResult<Hops> {
    Hops::new(count).map_err(|error| PyValueError::new_err(error.to_string()))
}

/// [`Retrieve::Subgraph`] from its words.
///
/// # Errors
/// A direction or a reach out of range.
pub fn subgraph(id: String, count: u8, way: &str) -> PyResult<Retrieve> {
    Ok(Retrieve::Subgraph {
        id,
        hops: hops(count)?,
        direction: direction(way)?,
    })
}
