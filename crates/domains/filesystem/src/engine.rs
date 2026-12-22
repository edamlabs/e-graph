//! The filesystem engine: the domain's side of the generic mechanism.

use engine::{Domain, Emit, Harvest, Reading, Source, Want};

use crate::adapters::FileAdapter;
use crate::facts::{Count, Facts};
use crate::model::{Entry, Tree};
use crate::view;

/// The filesystem domain: what its walk takes in, and how it counts tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filesystem {
    hidden: bool,
    ignores: bool,
    count: Count,
}

impl Filesystem {
    /// The same domain, walking hidden entries (a name starting with `.`) too when `hidden`.
    #[must_use]
    pub fn with_hidden(self, hidden: bool) -> Self {
        Self { hidden, ..self }
    }

    /// The same domain, leaving out what `.gitignore`, `.ignore` and `.git/info/exclude` exclude when `ignores`.
    #[must_use]
    pub fn with_ignores(self, ignores: bool) -> Self {
        Self { ignores, ..self }
    }

    /// The same domain, counting tokens by `count`.
    #[must_use]
    pub fn with_count(self, count: Count) -> Self {
        Self { count, ..self }
    }

    /// Whether the walk takes the entry at `path`: every one, or only those whose name is not hidden.
    #[must_use]
    pub fn takes(&self, path: &str) -> bool {
        self.hidden || !path.rsplit('/').next().is_some_and(|name| name.starts_with('.'))
    }
}

impl Domain for Filesystem {
    type Facts = Facts;

    fn enters(&self, dir: &str) -> bool {
        self.takes(dir)
    }

    fn wants(&self, path: &str) -> Want {
        if self.takes(path) { Want::Parse } else { Want::Skip }
    }

    fn ignores(&self) -> bool {
        self.ignores
    }

    fn reads(&self) -> Reading {
        Reading::Bytes
    }

    fn parse(&self, source: &Source, bytes: &[u8]) -> Facts {
        FileAdapter { count: self.count }.read(&source.path, bytes)
    }

    fn emit(&self, harvest: Harvest<Facts>) -> Emit {
        let tree = Tree {
            title: harvest.title,
            dirs: harvest.dirs,
            files: harvest
                .parsed
                .into_iter()
                .map(|(source, facts)| Entry {
                    path: source.path,
                    hash: source.hash,
                    facts,
                })
                .collect(),
            count: self.count,
        };
        Emit {
            graph: tree.graph(),
            view: view::of(),
        }
    }
}

#[cfg(test)]
mod tests;
