//! The contract every driver meets: what a driver is for, whichever language its store speaks.

use std::future::Future;

use kernel::model::graph::Graph;

use crate::retrieve::{Answer, Retrieve};

/// A store of one query language, opened and scoped: it takes a graph in and answers the basic questions about it.
///
/// What goes in under the driver's scope stays out of the others, and what a request names it names as the document
/// does ([`Retrieve`]); the answer is held equal to [`crate::retrieve::Reference`]. Both methods return `Send` futures:
/// a driver whose client is synchronous answers in its first poll.
pub trait Driver {
    /// What the driver's store, its statements or its mapping refuse with.
    type Error: std::error::Error;

    /// Ingests `graph` into the driver's scope by the store's bulk path, replacing what the scope held and nothing else.
    ///
    /// # Errors
    /// The graph or the mapping is refused, or the store fails.
    fn ingest(&mut self, graph: &Graph) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// The answer to `request`, read inside the driver's scope.
    ///
    /// # Errors
    /// The mapping is flat or has no scope, a name is refused, or the store fails.
    fn retrieve(&self, request: &Retrieve) -> impl Future<Output = Result<Answer, Self::Error>> + Send;
}
