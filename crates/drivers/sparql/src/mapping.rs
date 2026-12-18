//! How a graph is written as RDF: flat, or typed under an IRI base.
//!
//! Typed, a node is also an instance of the class its label names (`<base>Module`) and an edge also a triple whose
//! predicate its type names (`<base>IMPORTS`); the names come from [`egraph_core::naming`], one rule, injective or
//! refused, so an IRI local name never needs escaping. The `egraph:` terms stay beside them, and the document's own
//! labels stay as `eg:label`, so a read back returns the graph unchanged and the BFS keeps walking `eg:link`.

use egraph_core::naming::{Ident, Kind, Mode};

use crate::bank::TYPE_BASE;
use crate::error::Result;

/// How a driver writes a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    pub mode: Mode,
    /// The IRI every class and predicate starts with; it ends where a local name may begin (`/` or `#`).
    pub base: String,
}

impl Default for Mapping {
    fn default() -> Self {
        Self::new(Mode::Typed)
    }
}

impl Mapping {
    /// The mapping of a mode under the driver's own base.
    #[must_use]
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            base: TYPE_BASE.to_owned(),
        }
    }

    /// The IRI of the class a node label names.
    ///
    /// # Errors
    /// The label has no name.
    pub fn class(&self, label: &str) -> Result<String> {
        Ok(self.iri(&Ident::of(Kind::Node, label, None)?))
    }

    /// The IRI of the predicate an edge label names.
    ///
    /// # Errors
    /// The label has no name.
    pub fn predicate(&self, label: &str) -> Result<String> {
        Ok(self.iri(&Ident::of(Kind::Edge, label, None)?))
    }

    /// The IRI of an identifier under the base.
    #[must_use]
    pub fn iri(&self, ident: &Ident) -> String {
        format!("{}{ident}", self.base)
    }
}
