//! How a graph is written as RDF: flat, or typed under an IRI base.
//!
//! Typed, a node is also an instance of the class its label names (`<base>Module`) and an edge also a triple whose
//! predicate its type names (`<base>IMPORTS`); the names come from [`port`], one rule, injective or
//! refused, so an IRI local name never needs escaping. The `egraph:` terms stay beside them, and the document's own
//! labels stay as `eg:label`, so a read back returns the graph unchanged and a path keeps walking `eg:link`.

use port::mode::Mode;
use port::names::{Ident, Kind};
use port::scope::Scope;

use crate::bank::{SCOPE_SEGMENT, TYPE_BASE};
use crate::error::{Error, Result};

/// How a driver writes a graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    pub mode: Mode,
    /// The IRI every class and predicate starts with; it ends where a local name may begin (`/` or `#`).
    pub base: String,
    /// What a typed ingest owns in the store: its triples live in the named graph `<base>graph/<scope>`. Typed needs it.
    pub scope: Option<Scope>,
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
            scope: None,
        }
    }

    /// The named graph a typed ingest writes and reads; `None` for flat, which writes the store's default.
    ///
    /// # Errors
    /// The mapping is typed and has no scope.
    pub fn graph(&self) -> Result<Option<String>> {
        match (self.mode, &self.scope) {
            (Mode::Flat, _) => Ok(None),
            (Mode::Typed, Some(scope)) => Ok(Some(format!("{}{SCOPE_SEGMENT}{scope}", self.base))),
            (Mode::Typed, None) => Err(Error::NoScope),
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
