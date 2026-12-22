//! The store behind one door: open one, ingest a graph into the mapping's scope, retrieve from it.

use std::future::{Future, ready};
use std::path::Path;

use kernel::model::graph::Graph;
use port::driver::Driver;
use port::retrieve::{Answer, Retrieve};

use crate::bank::Engine;
use crate::engine::open;
use crate::engine::remote::{Remote, RemoteStore};
use crate::error::{Error, Result};
use crate::ingest::rdf;
use crate::mapping::Mapping;
use crate::retrieve::retrieve;
use crate::store::Triplestore;

/// An open triple store and the mapping its graph is written and read through.
pub struct Provider {
    store: Box<dyn Triplestore>,
    mapping: Mapping,
}

impl Provider {
    /// The store of `kind`, opened as [`open`] does, under `mapping`.
    ///
    /// # Errors
    /// The engine could not start.
    pub fn open(kind: Engine, work: &Path, mapping: Mapping) -> Result<Self> {
        Ok(Self::of(open(kind, work)?, mapping))
    }

    /// The store at a user's endpoint, under `mapping`.
    ///
    /// # Errors
    /// The endpoint is unreachable or refuses the login.
    pub fn remote(remote: Remote, mapping: Mapping) -> Result<Self> {
        Ok(Self::of(Box::new(RemoteStore::open(remote)?), mapping))
    }

    /// A store already open, under `mapping`.
    #[must_use]
    pub fn of(store: Box<dyn Triplestore>, mapping: Mapping) -> Self {
        Self { store, mapping }
    }
}

/// The store's client is synchronous: each method runs to its end when called, and its future is ready.
impl Driver for Provider {
    type Error = Error;

    fn ingest(&mut self, graph: &Graph) -> impl Future<Output = Result<()>> + Send {
        ready(rdf::ingest(self.store.as_mut(), graph, &self.mapping))
    }

    fn retrieve(&self, request: &Retrieve) -> impl Future<Output = Result<Answer>> + Send {
        ready(retrieve(self.store.as_ref(), &self.mapping, request))
    }
}

#[cfg(test)]
mod tests;
