//! `/jobs/<id>`: where a job is, what it left, and its cancellation.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use egraph_jobs::state::{JobId, Work};
use egraph_jobs::store::Store;

use crate::serve::Door;
use crate::serve::refusal::Refusal;
use crate::serve::work;

impl Door {
    fn job_status(&self, id: &JobId) -> Result<Response, Refusal> {
        let status = self.work.store()?.status(id).map_err(Refusal::Job)?;
        Ok(axum::Json(status).into_response())
    }

    /// What the job left: the document of an annotator, the content a content job read.
    fn job_result(&self, id: &JobId) -> Result<Response, Refusal> {
        let store: &Store = self.work.store()?;
        match store.spec(id).map_err(Refusal::Job)?.work {
            Work::Annotate => work::document(&store.result(id).map_err(Refusal::Job)?),
            Work::Fetch => work::document(&store.content(id).map_err(Refusal::Job)?),
        }
    }

    fn job_cancel(&self, id: &JobId) -> Result<Response, Refusal> {
        let status = self.work.store()?.cancel(id).map_err(Refusal::Job)?;
        Ok(axum::Json(status).into_response())
    }
}

/// A job call run off the loop: the store reads files, and a cancel waits for a process to go.
async fn job(door: Arc<Door>, id: String, call: fn(&Door, &JobId) -> Result<Response, Refusal>) -> Response {
    match tokio::task::spawn_blocking(move || call(&door, &JobId::named(&id))).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(refusal)) => refusal.into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}

pub async fn status(State(door): State<Arc<Door>>, Path(id): Path<String>) -> Response {
    job(door, id, Door::job_status).await
}

pub async fn result(State(door): State<Arc<Door>>, Path(id): Path<String>) -> Response {
    job(door, id, Door::job_result).await
}

pub async fn cancel(State(door): State<Arc<Door>>, Path(id): Path<String>) -> Response {
    job(door, id, Door::job_cancel).await
}
