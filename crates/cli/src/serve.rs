//! `egraph serve`: the lazy door. The projection once, as `project` writes it; the extrinsic layers per node or subtree,
//! asked for when the viewer, an SDK or an annotator needs them; and work on demand: annotators and content, inline or
//! as jobs.

mod annotate;
mod job;
mod refusal;
mod work;

use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Query, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_TYPE,
};
use axum::http::{HeaderValue, Method, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use content::resolver::Resolver;
use jobs::state::Aim;
use kernel::error::DoorCode;
use kernel::lookup::Lookup;
use kernel::model::annotation::Depth;
use serde::Deserialize;
use serde_json::json;

use crate::Failure;
use crate::serve::refusal::Refusal;
pub use crate::serve::work::Work;

const PROJECTION: &str = "/projection";
const ANNOTATIONS: &str = "/annotations";
const CONTENT: &str = "/content";
const LOAD: &str = "/load";
const SLICE: &str = "/slice";
const ANNOTATORS: &str = "/annotators";
const ANNOTATE: &str = "/annotate";
const JOB: &str = "/jobs/{id}";
const JOB_RESULT: &str = "/jobs/{id}/result";
const JSON: &str = "application/json";
const ANY: &str = "*";
const ALLOWED_METHODS: &str = "GET, POST, DELETE";
const ALLOWED_HEADERS: &str = "content-type";
const LISTENING: &str = "listening http://";
const SEPARATOR: char = ',';

/// What the door holds: the projection already written, the index the layers are read from, the resolver of the
/// literal content when it was given a root to read from, and the work it can run on demand.
struct Door {
    projection: Vec<u8>,
    lookup: Lookup,
    resolver: Option<Resolver>,
    work: Work,
}

/// `/annotations?node=<id>&depth=node|subtree&ns=<a,b>`: the node alone and every namespace when left out.
#[derive(Debug, Deserialize)]
struct Ask {
    node: String,
    depth: Option<Depth>,
    ns: Option<String>,
}

/// `/load` and `/content?node=<id>&depth=node|subtree[&async=true]`: the node alone when `depth` is left out.
#[derive(Debug, Deserialize)]
struct Fetch {
    node: String,
    depth: Option<Depth>,
    #[serde(default, rename = "async")]
    asynchronous: bool,
}

async fn projection(State(door): State<Arc<Door>>) -> Response {
    ([(CONTENT_TYPE, JSON)], door.projection.clone()).into_response()
}

async fn annotations(State(door): State<Arc<Door>>, Query(ask): Query<Ask>) -> Response {
    let namespaces: Vec<String> = ask
        .ns
        .iter()
        .flat_map(|list| list.split(SEPARATOR))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    let depth = ask.depth.unwrap_or(Depth::Node);
    let answer = tokio::task::spawn_blocking(move || door.lookup.run(&ask.node, depth, &namespaces)).await;
    match answer {
        Ok(Ok(slice)) => axum::Json(slice).into_response(),
        Ok(Err(error)) => Refusal::Core(error).into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}

/// `/load?node=<id>&depth=node|subtree`: what the node, or its subtree, weighs; the node alone when `depth` is left out.
async fn load(State(door): State<Arc<Door>>, Query(fetch): Query<Fetch>) -> Response {
    let depth = fetch.depth.unwrap_or(Depth::Node);
    let answer = tokio::task::spawn_blocking(move || door.lookup.load(&fetch.node, depth)).await;
    match answer {
        Ok(Ok(weight)) => axum::Json(weight).into_response(),
        Ok(Err(error)) => Refusal::Core(error).into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}

/// `/slice?node=<id>&depth=node|subtree`: the nodes of the slice, as the graph holds them, and the edges between them;
/// the node alone when `depth` is left out.
async fn slice(State(door): State<Arc<Door>>, Query(fetch): Query<Fetch>) -> Response {
    let depth = fetch.depth.unwrap_or(Depth::Node);
    let answer = tokio::task::spawn_blocking(move || {
        door.lookup
            .cut(&fetch.node, depth)
            .map(|(nodes, edges)| json!({ "node": fetch.node, "nodes": nodes, "edges": edges }))
    })
    .await;
    match answer {
        Ok(Ok(cut)) => axum::Json(cut).into_response(),
        Ok(Err(error)) => Refusal::Core(error).into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}

impl Door {
    /// The content of the node, or the job that will read it. Reading files is work: a load past the tuning's inline
    /// limit must be a job.
    fn content_run(&self, fetch: &Fetch) -> Result<Response, Refusal> {
        let depth = fetch.depth.unwrap_or(Depth::Node);
        let resolver = self.resolver.as_ref().ok_or(Refusal::NoRoot)?;
        let load = self.lookup.load(&fetch.node, depth).map_err(Refusal::Core)?;
        if fetch.asynchronous {
            return self.work.submit(&self.work.fetch(Aim {
                node: Some(fetch.node.clone()),
                depth: Some(depth),
                root: None,
            }));
        }
        self.work.admit(load.nodes)?;
        let content = resolver
            .resolve(&self.lookup, &[&fetch.node], depth)
            .map_err(Refusal::Core)?;
        work::document(&json!({ "node": fetch.node, "content": content }))
    }
}

async fn content(State(door): State<Arc<Door>>, Query(fetch): Query<Fetch>) -> Response {
    match tokio::task::spawn_blocking(move || door.content_run(&fetch)).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(refusal)) => refusal.into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}

/// `/annotators`: what the door can run, so a viewer knows which actions to offer.
async fn annotators(State(door): State<Arc<Door>>) -> Response {
    axum::Json(door.work.offered()).into_response()
}

/// Every answer is open to any origin, and a browser's preflight `OPTIONS` is answered before routing: a cross-origin
/// `POST` or `DELETE` is only sent once it is.
async fn open(request: Request<axum::body::Body>, next: Next) -> Response {
    let mut response = if request.method() == Method::OPTIONS {
        (
            StatusCode::NO_CONTENT,
            [
                (ACCESS_CONTROL_ALLOW_METHODS, ALLOWED_METHODS),
                (ACCESS_CONTROL_ALLOW_HEADERS, ALLOWED_HEADERS),
            ],
        )
            .into_response()
    } else {
        next.run(request).await
    };
    response
        .headers_mut()
        .insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static(ANY));
    response
}

async fn listen(door: Door, address: SocketAddr) -> io::Result<()> {
    let router = Router::new()
        .route(PROJECTION, get(projection))
        .route(ANNOTATIONS, get(annotations))
        .route(CONTENT, get(content))
        .route(LOAD, get(load))
        .route(SLICE, get(slice))
        .route(ANNOTATORS, get(annotators))
        .route(ANNOTATE, post(annotate::annotate))
        .route(JOB, get(job::status).delete(job::cancel))
        .route(JOB_RESULT, get(job::result))
        .layer(axum::middleware::from_fn(open))
        .with_state(Arc::new(door));
    let listener = tokio::net::TcpListener::bind(address).await?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{LISTENING}{}", listener.local_addr()?)?;
    stdout.flush()?;
    drop(stdout);
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            tokio::signal::ctrl_c().await.ok();
        })
        .await
}

/// Index the graph, write its projection once, and answer until interrupted.
pub fn run(
    lookup: Lookup,
    projection: Vec<u8>,
    resolver: Option<Resolver>,
    work: Work,
    address: SocketAddr,
) -> Result<(), Failure> {
    let io = |e: io::Error| Failure(DoorCode::Io.as_str(), format!("{address}: {e}"));
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(io)?
        .block_on(listen(
            Door {
                projection,
                lookup,
                resolver,
                work,
            },
            address,
        ))
        .map_err(io)
}
