//! What a driver can fail with.

use crate::model::{Algorithm, Engine};

/// A driver failure: the engine's own words, or what the document could not carry.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("bolt: {0}")]
    Bolt(#[from] neo4rs::Error),
    #[error("bolt value: {0}")]
    Value(#[from] neo4rs::DeError),
    #[error("ladybug: {0}")]
    Ladybug(#[from] lbug::Error),
    #[error("ladybug value: {0}")]
    Conversion(#[from] lbug::ConversionError),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("{engine} does not run {algorithm}: {reason}")]
    Unsupported {
        engine: Engine,
        algorithm: Algorithm,
        reason: &'static str,
    },
    #[error("{engine} is {found}, the statements are measured against {pinned}")]
    Version {
        engine: Engine,
        found: String,
        pinned: &'static str,
    },
    #[error("{algorithm} needs a source vertex")]
    Source { algorithm: Algorithm },
    #[error("unexpected result: {0}")]
    Shape(String),
    #[error("naming: {0}")]
    Naming(#[from] egraph_naming::NamingError),
    #[error("an edge names `{0}`, which the graph does not hold")]
    Dangling(String),
    #[error("the flat mapping has no typed labels or types to ask for")]
    Flat,
    #[error("a typed ingest needs a scope: it replaces what its own scope wrote and nothing else")]
    NoScope,
    #[error("the node label `{0}` is named as the marker every typed node carries")]
    Reserved(String),
    #[error("`{0}` is what an absent value is written as in the import files: a value cannot be it")]
    Absent(String),
    #[error("`LOAD CSV` does not keep a line break inside a value ({0:?}): load this graph over Bolt")]
    Multiline(String),
    #[error("the engine's own importer builds a whole database offline: {0}")]
    Offline(&'static str),
    #[error("docker: {0}")]
    Docker(String),
    #[error("dataset: {0}")]
    Dataset(String),
}

/// A driver result.
pub type Result<T> = std::result::Result<T, Error>;
