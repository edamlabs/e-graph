//! What every driver shares, kept out of the core: the naming rule, the scope an ingest owns, how a graph is written,
//! the retrieval vocabulary and the contract a driver meets.

pub mod driver;
pub mod mode;
pub mod names;
pub mod retrieve;
pub mod scope;
