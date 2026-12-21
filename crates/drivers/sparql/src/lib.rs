//! egraph SPARQL driver: a graph as RDF in a triple store and back, retrieved from, and an ontology as a graph.
//! It runs no algorithm: what a bench measures on these stores is `tests/bench/arms`.

pub mod bank;
pub mod build;
pub mod counts;
pub mod engine;
pub mod error;
pub mod mapping;
pub mod ontology;
pub mod rdf;
pub mod resource;
pub mod retrieve;
pub mod store;
