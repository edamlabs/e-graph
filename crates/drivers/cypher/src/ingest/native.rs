//! The engines' own importers: the files a driver stages for them.
//!
//! A driver's Bolt load is portable; an engine's importer is faster and has its own rules. What each one needs is
//! staged here, as the same typed, scoped graph the Bolt load writes (`:EGraph:Label` nodes with `scope` and `id`,
//! typed relationships carrying `label`, `weight` and `props`), so the read-back is the same.
//!
//! - [`neo4j`]: two CSV files for `neo4j-admin database import full`, which builds a whole database offline.
//! - [`docker`]: the throwaway container the offline Neo4j import runs in.
//! - [`memgraph`]: a CSV file per label and per group of edges, for `LOAD CSV` on a running server.
//!
//! Ladybug has no module here: its load already is `COPY` from CSV.

pub mod docker;
pub mod memgraph;
pub mod neo4j;

#[cfg(test)]
mod tests;
