//! The doors that open a [`Driver`]: a Cypher engine, a triple store, or the in-process oracle.

use std::path::PathBuf;
use std::str::FromStr;

use ::cypher::mapping::Mapping as CypherMapping;
use ::cypher::model::{Dialect, Engine as CypherEngine, Login};
use ::cypher::provider::Provider as CypherProvider;
use ::sparql::bank::Engine as SparqlEngine;
use ::sparql::engine::remote::{Login as SparqlLogin, Remote};
use ::sparql::mapping::Mapping as SparqlMapping;
use ::sparql::provider::Provider as SparqlProvider;
use clap::ValueEnum;
use port::mode::Mode;
use port::scope::Scope;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

use crate::driver::{Driver, DriverError, awaitable};
use crate::store::Store;

/// The member of a closed set of words named `word`.
fn word<T: ValueEnum>(word: &str, what: &str) -> PyResult<T> {
    T::from_str(word, false).map_err(|_| {
        let words: Vec<String> = T::value_variants()
            .iter()
            .filter_map(|v| v.to_possible_value().map(|p| p.get_name().to_owned()))
            .collect();
        PyValueError::new_err(format!("`{word}` is not {what}: {}", words.join(", ")))
    })
}

/// A value parsed by its own rule, its refusal a `ValueError`.
fn parsed<T: FromStr<Err: ToString>>(text: &str) -> PyResult<T> {
    text.parse()
        .map_err(|error: T::Err| PyValueError::new_err(error.to_string()))
}

/// A user and a password, both or neither.
///
/// # Errors
/// One without the other.
fn login(user: Option<String>, password: Option<String>) -> PyResult<Option<(String, String)>> {
    match (user, password) {
        (Some(user), Some(password)) => Ok(Some((user, password))),
        (None, None) => Ok(None),
        _ => Err(PyValueError::new_err(
            "a login is a user and a password: give both or neither",
        )),
    }
}

/// The mapping of a triple store: `mode`, IRIs under `base` (the driver's own when absent), and `scope`.
///
/// # Errors
/// A mode out of its set, a scope out of the naming rule.
fn triples(mode: &str, base: Option<String>, scope: Option<&str>) -> PyResult<SparqlMapping> {
    let mut mapping = SparqlMapping::new(parsed::<Mode>(mode)?);
    mapping.base = base.unwrap_or(mapping.base);
    mapping.scope = scope.map(parsed::<Scope>).transpose()?;
    Ok(mapping)
}

/// Opens a Cypher engine: `neo4j` or `memgraph` at `uri` (`host:port`, the test server's when absent) as `user` and
/// `password` (both or neither: the test login), or `ladybug` in process on `threads`. A typed ingest needs a `scope`.
///
/// # Errors
/// A word out of its set, a scope out of the naming rule, a user without a password.
#[pyfunction]
#[pyo3(signature = (engine, uri = None, *, mode = "typed", prefix = None, scope = None, dialect = "cypher", user = None, password = None, threads = 1))]
#[expect(clippy::too_many_arguments, reason = "the Python signature: keywords with defaults")]
pub fn cypher<'py>(
    py: Python<'py>,
    engine: &str,
    uri: Option<String>,
    mode: &str,
    prefix: Option<String>,
    scope: Option<&str>,
    dialect: &str,
    user: Option<String>,
    password: Option<String>,
    threads: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let engine: CypherEngine = word(engine, "a Cypher engine")?;
    let dialect: Dialect = word(dialect, "a dialect")?;
    let mapping = CypherMapping {
        mode: parsed(mode)?,
        prefix,
        scope: scope.map(parsed::<Scope>).transpose()?,
    };
    let login = login(user, password)?;
    let blocking = engine == CypherEngine::Ladybug;
    awaitable(py, blocking, async move {
        let login = login.as_ref().map(|(user, password)| Login { user, password });
        let provider = CypherProvider::open_at(engine, uri.as_deref(), login, dialect, threads, mapping)
            .await
            .map_err(|error| DriverError::new_err(error.to_string()))?;
        Ok(Driver::new(Store::Cypher(provider), engine.name(), blocking))
    })
}

/// Opens a triple store: `oxigraph` in process, or `qlever` and `fuseki` in the pinned containers the driver starts,
/// their files under `work` (a directory under the system's temporary one when absent). Typed IRIs start with `base`
/// (the driver's own when absent); a typed ingest needs a `scope`.
///
/// # Errors
/// A word out of its set, a scope out of the naming rule.
#[pyfunction]
#[pyo3(signature = (engine, work = None, *, mode = "typed", base = None, scope = None))]
pub fn sparql<'py>(
    py: Python<'py>,
    engine: &str,
    work: Option<PathBuf>,
    mode: &str,
    base: Option<String>,
    scope: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    let engine: SparqlEngine = word(engine, "a SPARQL engine")?;
    let mapping = triples(mode, base, scope)?;
    let work = work.unwrap_or_else(|| std::env::temp_dir().join("egraph-sparql"));
    awaitable(py, true, async move {
        let provider =
            SparqlProvider::open(engine, &work, mapping).map_err(|error| DriverError::new_err(error.to_string()))?;
        Ok(Driver::new(Store::Sparql(provider), engine.name(), true))
    })
}

/// Opens a user's own SPARQL 1.1 endpoint: SELECTs at `query`, writes by the Graph Store protocol at `store`, as
/// `user` and `password` (HTTP basic, both or neither). The driver starts and removes nothing; a typed ingest replaces
/// its `scope`'s named graph alone.
///
/// # Errors
/// A login without one half, a mode out of its set, a scope out of the naming rule.
#[pyfunction]
#[pyo3(signature = (query, store, *, mode = "typed", base = None, scope = None, user = None, password = None))]
#[expect(clippy::too_many_arguments, reason = "the Python signature: keywords with defaults")]
pub fn endpoint<'py>(
    py: Python<'py>,
    query: String,
    store: String,
    mode: &str,
    base: Option<String>,
    scope: Option<&str>,
    user: Option<String>,
    password: Option<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let login = login(user, password)?.map(|(user, password)| SparqlLogin { user, password });
    let mapping = triples(mode, base, scope)?;
    let remote = Remote { query, store, login };
    awaitable(py, true, async move {
        let provider =
            SparqlProvider::remote(remote, mapping).map_err(|error| DriverError::new_err(error.to_string()))?;
        Ok(Driver::new(Store::Sparql(provider), "remote", true))
    })
}

/// The oracle as a driver: it holds the last graph ingested and answers the five questions in process, as every
/// driver must.
#[pyfunction]
#[must_use]
pub fn reference() -> Driver {
    Driver::new(Store::Reference(None), "reference", true)
}
