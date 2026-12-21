//! `egraph.Driver`: one open store, asked from Python. Every method returns an awaitable; a store whose client is
//! synchronous runs on the tokio blocking pool, so neither the event loop nor a tokio worker waits on it.

use std::future::Future;
use std::sync::Arc;

use kernel::model::graph::Graph;
use port::retrieve::Retrieve;
use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyRuntimeError};
use pyo3::prelude::*;
use tokio::runtime::Handle;
use tokio::sync::RwLock;

use crate::answer::Reply;
use crate::document::{bytes, parse};
use crate::request::{direction, subgraph};
use crate::store::Store;

create_exception!(
    egraph,
    DriverError,
    PyException,
    "A store refused a request, in its own words."
);

/// Runs `job` for Python as an awaitable: on the blocking pool when the store is synchronous.
///
/// # Errors
/// The awaitable could not be made (no running event loop).
pub fn awaitable<'py, T, F>(py: Python<'py>, blocking: bool, job: F) -> PyResult<Bound<'py, PyAny>>
where
    F: Future<Output = PyResult<T>> + Send + 'static,
    T: for<'a> IntoPyObject<'a> + Send + 'static,
{
    pyo3_async_runtimes::tokio::future_into_py(py, async move {
        if blocking {
            let handle = Handle::current();
            tokio::task::spawn_blocking(move || handle.block_on(job))
                .await
                .map_err(|error| PyRuntimeError::new_err(error.to_string()))?
        } else {
            job.await
        }
    })
}

/// An open store: a Cypher engine, a triple store or the in-process oracle, shared by every task that holds it.
#[pyclass(frozen, module = "egraph")]
pub struct Driver {
    store: Arc<RwLock<Store>>,
    engine: &'static str,
    blocking: bool,
}

impl Driver {
    /// A driver over `store`, run on the blocking pool when `blocking`.
    #[must_use]
    pub fn new(store: Store, engine: &'static str, blocking: bool) -> Self {
        Self {
            store: Arc::new(RwLock::new(store)),
            engine,
            blocking,
        }
    }

    fn ask<'py>(&self, py: Python<'py>, request: Retrieve) -> PyResult<Bound<'py, PyAny>> {
        let store = Arc::clone(&self.store);
        awaitable(py, self.blocking, async move {
            store
                .read()
                .await
                .retrieve(&request)
                .await
                .map(Reply)
                .map_err(DriverError::new_err)
        })
    }
}

#[pymethods]
impl Driver {
    /// The engine's name: `neo4j`, `memgraph`, `ladybug`, `oxigraph`, `qlever`, `fuseki` or `reference`.
    #[getter]
    const fn engine(&self) -> &'static str {
        self.engine
    }

    /// Ingests a `graph/0.1` document (JSON text) into the store's scope, replacing what the scope held.
    fn ingest<'py>(&self, py: Python<'py>, graph: &Bound<'_, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (store, document) = (Arc::clone(&self.store), bytes(graph)?);
        awaitable(py, self.blocking, async move {
            let graph = parse::<Graph>(&document)?;
            store.write().await.ingest(graph).await.map_err(DriverError::new_err)
        })
    }

    /// The node `id` as `graph/0.1` JSON text, or `None`.
    fn lookup<'py>(&self, py: Python<'py>, id: String) -> PyResult<Bound<'py, PyAny>> {
        self.ask(py, Retrieve::Lookup { id })
    }

    /// The ids one edge from `id` in `direction` (`out`, `in`, `both`), over edges labelled `kind` when given.
    #[pyo3(signature = (id, direction = "out", kind = None))]
    fn neighbours<'py>(
        &self,
        py: Python<'py>,
        id: String,
        direction: &str,
        kind: Option<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let direction = self::direction(direction)?;
        self.ask(py, Retrieve::Neighbours { id, direction, kind })
    }

    /// The id pairs an edge labelled `kind` joins from a node labelled `source` to one labelled `target`; with
    /// `name`, only those whose target has that name.
    #[pyo3(signature = (source, kind, target, name = None))]
    fn pattern<'py>(
        &self,
        py: Python<'py>,
        source: String,
        kind: String,
        target: String,
        name: Option<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let request = Retrieve::Pattern {
            from: source,
            kind,
            to: target,
            name,
        };
        self.ask(py, request)
    }

    /// A shortest path by hops, following edge direction, from `source` to `target`: its ids, or `None`.
    fn path<'py>(&self, py: Python<'py>, source: String, target: String) -> PyResult<Bound<'py, PyAny>> {
        self.ask(
            py,
            Retrieve::Path {
                from: source,
                to: target,
            },
        )
    }

    /// The nodes within `hops` (1 to 3) of `id`, following `direction`, and every edge among them, as `graph/0.1`
    /// JSON text.
    #[pyo3(signature = (id, hops = 1, direction = "both"))]
    fn subgraph<'py>(&self, py: Python<'py>, id: String, hops: u8, direction: &str) -> PyResult<Bound<'py, PyAny>> {
        self.ask(py, subgraph(id, hops, direction)?)
    }

    fn __repr__(&self) -> String {
        format!("<egraph.Driver {}>", self.engine)
    }
}
