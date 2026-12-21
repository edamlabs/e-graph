//! Contract documents as they cross from Python: JSON text, `str` or `bytes`, copied once and parsed off the GIL.

use kernel::model::graph::Graph;
use kernel::model::relabel::Relabel;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use serde::de::DeserializeOwned;

/// The bytes of a JSON document given as `str` or `bytes`.
///
/// # Errors
/// Anything else.
pub fn bytes(value: &Bound<'_, PyAny>) -> PyResult<Vec<u8>> {
    value
        .extract::<&[u8]>()
        .map(<[u8]>::to_vec)
        .or_else(|_| value.extract::<&str>().map(|text| text.as_bytes().to_vec()))
        .map_err(|_| PyTypeError::new_err("a contract document is JSON text: str or bytes"))
}

/// The document `bytes` hold, refused as the contract refuses it.
///
/// # Errors
/// Not JSON, or not a document of that contract.
pub fn parse<T: DeserializeOwned>(bytes: &[u8]) -> PyResult<T> {
    serde_json::from_slice(bytes).map_err(|error| PyValueError::new_err(error.to_string()))
}

/// JSON text of a contract value.
///
/// # Errors
/// A value serde cannot write (a non-finite number).
pub fn text<T: serde::Serialize>(value: &T) -> PyResult<String> {
    serde_json::to_string(value).map_err(|error| PyValueError::new_err(error.to_string()))
}

/// `graph` renamed by the `relabel/0.1` map `rules`: the graph as JSON text, then the node and the edge keys that
/// matched no label. Runs off the GIL.
///
/// # Errors
/// Either document is not JSON or not of its contract, or a label is renamed to nothing.
#[pyfunction]
pub fn relabel(
    py: Python<'_>,
    graph: &Bound<'_, PyAny>,
    rules: &Bound<'_, PyAny>,
) -> PyResult<(String, Vec<String>, Vec<String>)> {
    let (graph, rules) = (bytes(graph)?, bytes(rules)?);
    py.detach(|| {
        let relabeled = kernel::relabel(parse::<Graph>(&graph)?, &parse::<Relabel>(&rules)?)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        Ok((text(&relabeled.graph)?, relabeled.unused.nodes, relabeled.unused.edges))
    })
}
