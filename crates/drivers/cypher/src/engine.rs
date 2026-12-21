//! The engines, one driver each: a connection or an in-process database that loads a graph, reads it back and answers
//! a retrieval request.
//!
//! - [`bolt`]: the session Neo4j and Memgraph share.
//! - [`neo4j`], [`memgraph`]: the servers, over Bolt.
//! - [`ladybug`]: the embedded database, in process.

pub mod bolt;
pub mod ladybug;
pub mod memgraph;
pub mod neo4j;
