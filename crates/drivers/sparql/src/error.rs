//! The failures of the driver, each naming where it came from.

use std::io;

use thiserror::Error;

/// What can go wrong between a graph, a triple store and a result file.
#[derive(Debug, Error)]
pub enum Error {
    #[error("io: {0}")]
    Io(#[from] io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("rdf: {0}")]
    Rdf(String),
    #[error("sparql: {0}")]
    Sparql(String),
    #[error("http: {0}")]
    Http(String),
    #[error("docker: {0}")]
    Docker(String),
    #[error("dataset: {0}")]
    Dataset(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("naming: {0}")]
    Naming(#[from] egraph_naming::NamingError),
    #[error("graph: {0}")]
    Graph(String),
    #[error("a typed ingest needs a scope: it replaces its own named graph and nothing else")]
    NoScope,
}

impl From<oxigraph::store::StorageError> for Error {
    fn from(error: oxigraph::store::StorageError) -> Self {
        Self::Rdf(error.to_string())
    }
}

/// The driver's result.
pub type Result<T> = std::result::Result<T, Error>;
