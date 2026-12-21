//! The Cypher family of drivers: a `graph/0.1` document loaded into Neo4j, Memgraph or Ladybug, read back and
//! retrieved from. What each engine computes natively is measured in `tests/bench/arms`, never here.
//!
//! By role: [`engine`] opens and talks to one engine, [`ingest`] prepares and loads a graph, [`retrieve`] answers a
//! request, [`bank`] holds every literal. [`provider`] is the one door over the three engines.

pub mod bank;
pub mod engine;
pub mod error;
pub mod ingest;
pub mod mapping;
pub mod memory;
pub mod model;
pub mod provider;
#[cfg(feature = "raw")]
pub mod raw;
pub mod retrieve;
