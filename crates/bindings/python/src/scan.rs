//! A tree read through the filesystem domain, as `egraph scan --domain filesystem` reads it.

use std::path::PathBuf;

use filesystem::engine::Filesystem;
use filesystem::facts::Count;
use pyo3::exceptions::{PyOSError, PyValueError};
use pyo3::prelude::*;

use crate::document::text;

/// The tree at `root` as `graph/0.1` and `view/0.1` JSON text: hidden entries and what ignore files exclude only when
/// asked, tokens counted by `tokens` (`estimate` or `o200k`). Runs off the GIL.
///
/// # Errors
/// An unknown token count, or a tree that cannot be walked or read.
#[pyfunction]
#[pyo3(signature = (root, *, hidden = false, ignores = false, tokens = "estimate"))]
pub fn scan(py: Python<'_>, root: PathBuf, hidden: bool, ignores: bool, tokens: &str) -> PyResult<(String, String)> {
    let count = tokens.parse::<Count>().map_err(PyValueError::new_err)?;
    let domain = Filesystem::default()
        .with_hidden(hidden)
        .with_ignores(ignores)
        .with_count(count);
    py.detach(move || {
        let emit = engine::run(&domain, &root)
            .map_err(|error| PyOSError::new_err(format!("{}: {}", error.path.display(), error.source)))?;
        Ok((text(&emit.graph)?, text(&emit.view)?))
    })
}
