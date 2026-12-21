//! A retrieval answer as Python reads it: what the `graph/0.1` contract names (a node, a subgraph) as JSON text,
//! everything else as Python values.

use port::retrieve::Answer;
use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;
use pyo3::types::PyFrozenSet;

use crate::document::text;

/// An [`Answer`] on its way to Python: a node `str | None`, ids `frozenset[str]`, pairs
/// `frozenset[tuple[str, str]]`, a path `list[str] | None`, a subgraph `str`.
#[derive(Debug)]
pub struct Reply(pub Answer);

impl<'py> IntoPyObject<'py> for Reply {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Self::Output> {
        match self.0 {
            Answer::Node(node) => node.as_ref().map(text).transpose()?.into_bound_py_any(py),
            Answer::Ids(ids) => PyFrozenSet::new(py, ids)?.into_bound_py_any(py),
            Answer::Pairs(pairs) => PyFrozenSet::new(py, pairs)?.into_bound_py_any(py),
            Answer::Path(path) => path.map(|path| path.ids().to_vec()).into_bound_py_any(py),
            Answer::Subgraph(graph) => text(&graph)?.into_bound_py_any(py),
        }
    }
}
