//! JavaScript and TypeScript, parsed by `oxc_parser`. Functions, measures, imports and module resolution follow
//! Archify's TypeScript adapter (`extract/ts/{functions,index}.mjs`, `graphs/module.mjs` @ 694919b8) so the two
//! graphs compare. Resolution is TypeScript's `Bundler` mode run over the scan's tree, never the filesystem.

mod config;
mod parse;
mod scope;
mod visit;

use engine::Source;

use crate::adapters::script::parse::Collect;
use crate::adapters::script::scope::Project;
use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::script as bank;
use crate::bank::traits;
use crate::facts::{Dialect, Facts};

/// The JavaScript and TypeScript language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Script;

impl Language for Script {
    fn name(&self, path: &str) -> &'static str {
        let extension = path.rsplit_once('.').map_or("", |(_, e)| e);
        if traits::TYPESCRIPT_EXTENSIONS.contains(&extension) {
            traits::TYPESCRIPT
        } else {
            traits::JAVASCRIPT
        }
    }

    fn extensions(&self) -> &'static [&'static str] {
        bank::EXTENSIONS
    }

    fn manifests(&self) -> &'static [&'static str] {
        bank::MANIFESTS
    }

    fn dialect(&self) -> Dialect {
        Dialect::Script
    }

    fn parse(&self, source: &Source) -> Facts {
        Collect::of(source)
    }

    fn scope<'a>(&'a self, tree: &'a Tree, _files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Project::of(tree))
    }
}

#[cfg(test)]
mod tests;
