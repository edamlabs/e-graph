//! The port: what the driver asks of a triple store, whichever engine answers.

use std::collections::BTreeMap;

use oxigraph::model::{GraphName, Triple};

use crate::error::Result;

/// One solution of a SELECT: variable name to the lexical value; an unbound variable is absent.
pub type Row = BTreeMap<String, String>;

/// Triples as they are made, each when pulled: a load holds one batch of them, not the graph. An error is an item, and
/// ends what the store takes.
pub type Triples<'a> = Box<dyn Iterator<Item = Result<Triple>> + 'a>;

/// A triple store that loads triples in bulk and answers SELECT statements.
pub trait Triplestore: Send + Sync {
    /// The engine's name and version as it reports them.
    fn version(&self) -> String;

    /// Replace the content with `triples`, in the engine's fastest bulk path, pulling them as it writes.
    ///
    /// # Errors
    /// The engine refused the data or could not be reached.
    fn load(&mut self, triples: Triples<'_>) -> Result<()>;

    /// Replace one graph with `triples` and touch no other: the default graph or a named one. A typed ingest lives here;
    /// [`Self::load`] is the bench's, which owns the whole store.
    ///
    /// # Errors
    /// The engine refused the data or could not be reached.
    fn replace(&mut self, graph: GraphName, triples: Triples<'_>) -> Result<()>;

    /// Run a SELECT and return its solutions.
    ///
    /// # Errors
    /// The statement failed or the engine could not be reached.
    fn select(&self, statement: &str) -> Result<Vec<Row>>;

    /// Resident memory of the engine in kB, 0 when it cannot be read.
    fn rss_kb(&self) -> u64;
}
