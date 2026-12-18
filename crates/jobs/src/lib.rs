//! Heavy annotators as jobs: an id per (annotator, graph), a store any process can poll, a worker process, and an
//! async in-process API for Rust callers. Built on tokio, so the plain scan, which links only the engine, never does.
//!
//! The id is the SHA-256 of the manifest, the digest of the graph and the scope: the same job submitted twice is one.

pub mod exec;
pub mod fetch;
pub mod local;
pub mod slice;
pub mod state;
pub mod store;
pub mod worker;
