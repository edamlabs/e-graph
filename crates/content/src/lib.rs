//! The literal content a node stands for, read lazily: the graph carries a locator (`uri`, a byte range, a digest of
//! the file), and a [`resolver::Resolver`] turns it into text, `stale` or `missing` by the port of its uri scheme.
//! Depends on `egraph-core` alone: the core keeps the locator opaque, this crate is the one that reads it.

pub mod bank;
pub mod content;
pub mod file;
pub mod locator;
pub mod port;
pub mod resolver;
