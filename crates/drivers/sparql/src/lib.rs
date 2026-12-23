//! egraph SPARQL driver: a graph as RDF in a triple store and back, retrieved from.
//! It runs no algorithm: what a bench measures on these stores is `tests/bench/arms`.

pub mod bank;
pub mod build;
pub mod engine;
pub mod error;
pub mod ingest;
pub mod mapping;
pub mod provider;
pub mod retrieve;
pub mod store;
