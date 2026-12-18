//! `egraph serve`: the lazy door. The projection once, as `project` writes it; the extrinsic layers per node or subtree,
//! asked for when the viewer, an SDK or an annotator needs them.

use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Query, State};
use axum::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use egraph_content::resolver::Resolver;
use egraph_core::error::{Code, Error};
use egraph_core::lookup::Lookup;
use egraph_core::model::annotation::Depth;
use serde::Deserialize;
use serde_json::json;

use crate::Failure;

const PROJECTION: &str = "/projection";
const ANNOTATIONS: &str = "/annotations";
const CONTENT: &str = "/content";
const LOAD: &str = "/load";
const NO_ROOT: &str = "no-root";
const JSON: &str = "application/json";
const ANY: &str = "*";
const LISTENING: &str = "listening http://";
const SEPARATOR: char = ',';

/// What the door holds: the projection already written, the index the layers are read from, and the resolver of the
/// literal content when it was given a root to read from.
struct Door {
    projection: Vec<u8>,
    lookup: Lookup,
    resolver: Option<Resolver>,
}

/// `/annotations?node=<id>&depth=node|subtree&ns=<a,b>`: the node alone and every namespace when left out.
#[derive(Debug, Deserialize)]
struct Ask {
    node: String,
    depth: Option<Depth>,
    ns: Option<String>,
}

/// `/content?node=<id>&depth=node|subtree`: the node alone when `depth` is left out.
#[derive(Debug, Deserialize)]
struct Fetch {
    node: String,
    depth: Option<Depth>,
}

/// A refusal as the door answers it: its status, and its code and message as JSON.
enum Refusal {
    Core(Error),
    /// The door was started without `--root`: there is nowhere to read content from.
    NoRoot,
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
        };
        (status, axum::Json(json!({ "code": code, "message": message }))).into_response()
    }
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

async fn content(State(door): State<Arc<Door>>, Query(fetch): Query<Fetch>) -> Response {
    let depth = fetch.depth.unwrap_or(Depth::Node);
    let answer = tokio::task::spawn_blocking(move || {
        let resolver = door.resolver.as_ref().ok_or(Refusal::NoRoot)?;
        resolver
            .resolve(&door.lookup, &[&fetch.node], depth)
            .map(|content| json!({ "node": fetch.node, "content": content }))
            .map_err(Refusal::Core)
    })
    .await;
    match answer {
        Ok(Ok(body)) => axum::Json(body).into_response(),
        Ok(Err(refusal)) => refusal.into_response(),
        Err(join) => (StatusCode::INTERNAL_SERVER_ERROR, join.to_string()).into_response(),
    }
}

async fn open(mut response: Response) -> Response {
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
        .layer(axum::middleware::map_response(open))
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
    address: SocketAddr,
) -> Result<(), Failure> {
    let io = |e: io::Error| Failure("io", format!("{address}: {e}"));
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(io)?
        .block_on(listen(
            Door {
                projection,
                lookup,
                resolver,
            },
            address,
        ))
        .map_err(io)
}
