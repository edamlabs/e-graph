//! `/annotate`: an annotator over a node or its subtree, answered inline or kept as a job.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use egraph_core::model::annotation::Depth;
use egraph_jobs::exec::Exec;
use egraph_jobs::state::Aim;
use serde::Deserialize;

use crate::serve::Door;
use crate::serve::refusal::Refusal;
use crate::serve::work;

/// `/annotate?node=<id>&depth=node|subtree&ns=<name>[&async=true]`: the node alone when `depth` is left out.
#[derive(Debug, Deserialize)]
pub struct Run {
    node: String,
    ns: String,
    depth: Option<Depth>,
    #[serde(default, rename = "async")]
    asynchronous: bool,
}

impl Door {
    /// The `annotation/0.1` document of the annotator over the node, or the job that will leave it.
    fn annotate_run(&self, run: &Run) -> Result<Response, Refusal> {
        let depth = run.depth.unwrap_or(Depth::Node);
        let (annotator, spec) = self.work.annotate(
            &run.ns,
            Aim {
                node: Some(run.node.clone()),
                depth: Some(depth),
                root: None,
            },
        )?;
        let load = self.lookup.load(&run.node, depth).map_err(Refusal::Core)?;
        if run.asynchronous {
            return self.work.submit(&spec);
        }
        self.work.admit(load.nodes)?;
        let outcome = Exec::run(self.lookup.graph(), annotator, &spec, &|_| ()).map_err(Refusal::Job)?;
        work::document(&outcome.document)
    }
}

pub async fn annotate(State(door): State<Arc<Door>>, Query(run): Query<Run>) -> Response {
    match tokio::task::spawn_blocking(move || door.annotate_run(&run)).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(refusal)) => refusal.into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}
