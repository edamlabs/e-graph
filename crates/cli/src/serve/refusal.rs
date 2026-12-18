//! What the door answers when it will not do what was asked: a status, and `{code, message}`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use egraph_core::error::{Code, Error};
use egraph_jobs::store;
use serde_json::json;

const NO_ROOT: &str = "no-root";
const NO_ANNOTATORS: &str = "no-annotators";
const NO_JOBS: &str = "no-jobs";
const UNKNOWN_ANNOTATOR: &str = "unknown-annotator";
const UNKNOWN_JOB: &str = "unknown-job";
const TOO_LARGE: &str = "too-large";
const NOT_READY: &str = "not-ready";
const SOURCE_SCOPE: &str = "source-scope";
const INTERNAL: &str = "internal";

/// A refusal as the door answers it: its status, and its code and message as JSON.
pub enum Refusal {
    Core(Error),
    /// The door was started without `--root`: there is nowhere to read content from.
    NoRoot,
    /// The door was started without `--annotators`.
    NoAnnotators,
    /// The door was started without `--jobs`: an async ask has nowhere to keep its job.
    NoJobs,
    UnknownAnnotator(String),
    /// A source annotator reads files beside the parse: a finished graph has nothing for it to read.
    SourceScope(String),
    /// More nodes than the tuning lets the door run inline.
    TooLarge {
        nodes: usize,
        limit: usize,
    },
    Job(store::Error),
    /// Something the door could not do for a reason of its own.
    Internal(String),
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Core(error) => (
                match error.code {
                    Code::UnknownNode => StatusCode::NOT_FOUND,
                    _ => StatusCode::BAD_REQUEST,
                },
                error.code.as_str(),
                error.message,
            ),
            Self::NoRoot => (
                StatusCode::NOT_FOUND,
                NO_ROOT,
                "this door was started without --root: it has no content to read".to_owned(),
            ),
            Self::NoAnnotators => (
                StatusCode::NOT_FOUND,
                NO_ANNOTATORS,
                "this door was started without --annotators: it has none to run".to_owned(),
            ),
            Self::NoJobs => (
                StatusCode::NOT_FOUND,
                NO_JOBS,
                "this door was started without --jobs: it has nowhere to keep a job".to_owned(),
            ),
            Self::UnknownAnnotator(name) => (
                StatusCode::NOT_FOUND,
                UNKNOWN_ANNOTATOR,
                format!("no annotator writes the namespace `{name}`"),
            ),
            Self::SourceScope(name) => (
                StatusCode::BAD_REQUEST,
                SOURCE_SCOPE,
                format!("`{name}` reads sources beside the parse: it has nothing to read in a finished graph"),
            ),
            Self::TooLarge { nodes, limit } => (
                StatusCode::PAYLOAD_TOO_LARGE,
                TOO_LARGE,
                format!("{nodes} nodes are more than the {limit} this door runs inline: ask again with async=true"),
            ),
            Self::Job(store::Error::Unknown(id)) => (
                StatusCode::NOT_FOUND,
                UNKNOWN_JOB,
                store::Error::Unknown(id).to_string(),
            ),
            Self::Job(error @ store::Error::NotReady { .. }) => (StatusCode::CONFLICT, NOT_READY, error.to_string()),
            Self::Job(error) => (StatusCode::INTERNAL_SERVER_ERROR, INTERNAL, error.to_string()),
            Self::Internal(message) => (StatusCode::INTERNAL_SERVER_ERROR, INTERNAL, message),
        };
        (status, axum::Json(json!({ "code": code, "message": message }))).into_response()
    }
}
