//! What an arm can fail with.

use cypher::model::Engine;

use crate::model::Algorithm;

/// An arm failure: the engine's own words, or what the bench could not do with its answer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Cypher(#[from] cypher::error::Error),
    #[error(transparent)]
    Sparql(#[from] sparql::error::Error),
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
    #[error("{algorithm} needs a source vertex")]
    Source { algorithm: Algorithm },
    #[error("unexpected result: {0}")]
    Shape(String),
    #[error("docker: {0}")]
    Docker(String),
    #[error("dataset: {0}")]
    Dataset(String),
}

/// An arm result.
pub type Result<T> = std::result::Result<T, Error>;
