//! A tree read through a domain, as `egraph scan --domain <domain>` reads it.

use std::path::{Path, PathBuf};

use filesystem::engine::Filesystem;
use filesystem::facts::Count;
use ontology::engine::Ontology;
use ontology::view::Reading;
use pyo3::exceptions::{PyOSError, PyValueError};
use pyo3::prelude::*;

use crate::document::text;

/// The domains `scan` reads through, by the word the CLI names them by.
const FILESYSTEM: &str = "filesystem";
const ONTOLOGY: &str = "ontology";

fn scan_run<D: engine::Domain>(domain: &D, root: &Path) -> PyResult<(String, String)> {
    let emit = engine::run(domain, root)
        .map_err(|error| PyOSError::new_err(format!("{}: {}", error.path.display(), error.source)))?;
    Ok((text(&emit.graph)?, text(&emit.view)?))
}

/// The tree at `root` through `domain` as `graph/0.1` and `view/0.1` JSON text. Filesystem: hidden entries and what
/// ignore files exclude only when asked, tokens counted by `tokens` (`estimate` or `o200k`). Ontology: classes read by
/// `reading` (`containment` or `layers`), each file classified by the OWL 2 DL reasoner when `reason`. Runs off the GIL.
///
/// # Errors
/// An unknown domain, token count or reading, or a tree that cannot be walked or read.
#[pyfunction]
#[expect(clippy::too_many_arguments, reason = "the Python signature: keywords with defaults")]
#[pyo3(signature = (root, *, domain = FILESYSTEM, hidden = false, ignores = false, tokens = "estimate", reading = "containment", reason = false))]
pub fn scan(
    py: Python<'_>,
    root: PathBuf,
    domain: &str,
    hidden: bool,
    ignores: bool,
    tokens: &str,
    reading: &str,
    reason: bool,
) -> PyResult<(String, String)> {
    match domain {
        FILESYSTEM => {
            let count = tokens.parse::<Count>().map_err(PyValueError::new_err)?;
            let domain = Filesystem::default()
                .with_hidden(hidden)
                .with_ignores(ignores)
                .with_count(count);
            py.detach(move || scan_run(&domain, &root))
        }
        ONTOLOGY => {
            let reading = reading.parse::<Reading>().map_err(PyValueError::new_err)?;
            let domain = Ontology::default().with_reading(reading).with_reason(reason);
            py.detach(move || scan_run(&domain, &root))
        }
        _ => Err(PyValueError::new_err(format!(
            "unknown domain `{domain}`: one of {FILESYSTEM}, {ONTOLOGY}"
        ))),
    }
}
