//! Rust, parsed by `syn`. Functions, measures and `use` resolution follow Archify's Rust helper
//! (`extract/rust/index.mjs` and `extract/rust/src/main.rs` @ 694919b8) so the two graphs compare.
//!
//! A file is parsed alone, so what resolution needs travels in [`Facts::declares`] as records
//! `<tag> <known> <path> [extra]` (tags in `bank::rust`): `path` is the inline-module chain plus the name,
//! `known` whether the item is certainly in the source profile. Imports carry their origin in `level` and the
//! inline-module chain they sit in as `names`. The crate's module tree is walked in [`Scope`], where the
//! manifests are known.

mod cfg;
mod modules;
mod parse;
mod scope;
mod targets;

use egraph_engine::Source;

use crate::adapters::rust::parse::Walk;
use crate::adapters::rust::scope::Project;
use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::rust as bank;
use crate::facts::Facts;

/// The Rust language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Rust;

impl Language for Rust {
    fn extensions(&self) -> &'static [&'static str] {
        &["rs"]
    }

    fn manifests(&self) -> &'static [&'static str] {
        &[bank::MANIFEST]
    }

    fn parse(&self, source: &Source) -> Facts {
        Walk::of(source)
    }

    fn scope<'a>(&'a self, tree: &'a Tree, files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Project::of(tree, files))
    }
}
