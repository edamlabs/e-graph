//! C, parsed by `tree-sitter-c`. The walk and the include resolution are C++'s ([`Walk`], [`Includes`]) over C's
//! table of node kinds: C++ is the grammar's superset, so it owns them and C borrows. The gaps are written there.
//!
//! `.h` belongs to C: a `.h` in a C++ tree is parsed as C, a known limit.

use engine::Source;

use crate::adapters::cpp::{Includes, Walk};
use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::cpp as bank;
use crate::bank::traits;
use crate::facts::{Dialect, Facts};

/// The C language adapter.
#[derive(Debug, Clone, Copy)]
pub struct C;

impl Language for C {
    fn name(&self, _path: &str) -> &'static str {
        traits::C
    }

    fn extensions(&self) -> &'static [&'static str] {
        bank::C.extensions
    }

    fn dialect(&self) -> Dialect {
        Dialect::Include
    }

    fn parse(&self, source: &Source) -> Facts {
        Walk::parse(&bank::C, source)
    }

    fn scope<'a>(&'a self, tree: &'a Tree, _files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Includes::of(tree))
    }
}

#[cfg(test)]
mod tests;
