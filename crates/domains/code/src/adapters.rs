//! Language adapters: one file each, all behind [`Language`], all returning the same [`Facts`].

pub mod python;

use egraph_engine::Source;
use foldhash::{HashSet, HashSetExt};

use crate::facts::{Facts, Import};

/// The files of one language in the tree, as its imports resolve against them.
#[derive(Debug, Default)]
pub struct Tree {
    pub files: HashSet<String>,
    pub dirs: HashSet<String>,
}

impl Tree {
    /// The tree of a set of paths, with every directory above them.
    pub fn of<'p>(paths: impl Iterator<Item = &'p str>) -> Self {
        let mut tree = Self {
            files: HashSet::new(),
            dirs: HashSet::new(),
        };
        paths.for_each(|path| {
            tree.files.insert(path.to_owned());
            path.match_indices('/').for_each(|(at, _)| {
                tree.dirs.insert(path[..at].to_owned());
            });
        });
        tree
    }
}

/// A language: how one of its files is parsed, and how one of its imports finds its file.
pub trait Language: Sync {
    /// File extensions it reads, without the dot.
    fn extensions(&self) -> &'static [&'static str];
    /// Facts of one file.
    fn parse(&self, source: &Source) -> Facts;
    /// Files an import of `from` lands on, inside the tree.
    fn resolve(&self, import: &Import, from: &str, tree: &Tree) -> Vec<String>;
}

/// Every language the domain reads: the registry, one row each.
pub static LANGUAGES: &[&dyn Language] = &[&python::Python];

/// The language that reads a path, by its extension.
#[must_use]
pub fn of(path: &str) -> Option<&'static dyn Language> {
    let extension = path.rsplit_once('.').map(|(_, e)| e)?;
    LANGUAGES
        .iter()
        .copied()
        .find(|language| language.extensions().contains(&extension))
}
