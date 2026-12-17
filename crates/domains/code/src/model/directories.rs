//! The directories of one module: the tree its files sit in, below the directory they all share, a chain of
//! single-child directories without files of their own compacted into one container.

use std::collections::{BTreeMap, BTreeSet};

use egraph_core::model::annotation::Values;
use egraph_core::model::graph::Node;
use foldhash::HashMap;
use serde_json::json;

use crate::bank;
use crate::model::Model;

/// A directory container: its path from the module's base, its own name, and the directory it hangs from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directory {
    /// Its path from the module's base: what its id is made of.
    pub path: String,
    /// The segment, or compacted chain of segments, below its parent.
    pub name: String,
    /// The path of the directory it hangs from; the module when `None`.
    pub parent: Option<String>,
}

/// The directory containers of a module and where each of its files hangs.
#[derive(Debug, Default)]
pub struct Directories {
    base: String,
    kept: Vec<Directory>,
}

impl Directories {
    /// The longest directory, at a segment boundary, that every one of `dirs` lies within.
    fn of_base(dirs: &[&str]) -> String {
        let within = |dir: &str, base: &str| {
            base.is_empty() || dir == base || dir.strip_prefix(base).is_some_and(|rest| rest.starts_with('/'))
        };
        dirs.iter()
            .copied()
            .reduce(|base, dir| {
                std::iter::once(base)
                    .chain(base.rmatch_indices('/').map(|(at, _)| &base[..at]))
                    .find(|&up| within(dir, up))
                    .unwrap_or(&base[..0])
            })
            .unwrap_or_default()
            .to_owned()
    }

    fn of_relative<'a>(&self, dir: &'a str) -> &'a str {
        dir.strip_prefix(self.base.as_str())
            .unwrap_or(dir)
            .trim_start_matches('/')
    }

    fn of_prefixes(paths: &BTreeSet<&str>) -> BTreeSet<String> {
        paths
            .iter()
            .flat_map(|path| {
                path.match_indices('/')
                    .map(|(at, _)| &path[..at])
                    .chain(std::iter::once(*path))
            })
            .map(str::to_owned)
            .collect()
    }

    /// The directories of the files at `paths`, all of one module.
    #[must_use]
    pub fn of(paths: &[&str]) -> Self {
        let dirs = paths
            .iter()
            .map(|path| path.rsplit_once('/').map_or("", |(dir, _)| dir))
            .collect::<Vec<_>>();
        let mut found = Self {
            base: Self::of_base(&dirs),
            kept: Vec::new(),
        };
        let holding = dirs
            .iter()
            .map(|dir| found.of_relative(dir))
            .filter(|dir| !dir.is_empty())
            .collect::<BTreeSet<_>>();
        let every = Self::of_prefixes(&holding);
        let children = every
            .iter()
            .fold(HashMap::default(), |mut count: HashMap<&str, usize>, path| {
                *count.entry(path.rsplit_once('/').map_or("", |(up, _)| up)).or_default() += 1;
                count
            });
        let keeps = |path: &str| holding.contains(path) || children.get(path).is_some_and(|&n| n > 1);
        found.kept = every
            .iter()
            .filter(|path| keeps(path))
            .map(|path| {
                let parent = std::iter::successors(path.rsplit_once('/'), |(up, _)| up.rsplit_once('/'))
                    .map(|(up, _)| up)
                    .find(|up| keeps(up));
                Directory {
                    path: path.clone(),
                    name: parent.map_or(path.as_str(), |up| &path[up.len() + 1..]).to_owned(),
                    parent: parent.map(str::to_owned),
                }
            })
            .collect();
        found
    }

    /// The directory containers, parents before their children.
    #[must_use]
    pub fn all(&self) -> &[Directory] {
        &self.kept
    }

    /// The path of the directory container a file at `path` hangs from; `None` when it hangs from the module.
    #[must_use]
    pub fn home<'a>(&self, path: &'a str) -> Option<&'a str> {
        Some(self.of_relative(path.rsplit_once('/').map_or("", |(dir, _)| dir))).filter(|dir| !dir.is_empty())
    }

    /// The id of the directory container at `path` in the module `slug`.
    #[must_use]
    pub fn id(slug: &str, path: &str) -> String {
        format!("dir:{slug}/{path}")
    }

    /// The directory containers of module `slug` as graph nodes: named by their segment, labelled by it too.
    pub fn nodes<'a>(&'a self, slug: &'a str) -> impl Iterator<Item = Node> + 'a {
        self.kept.iter().map(move |directory| Node {
            id: Self::id(slug, &directory.path),
            label: bank::DIRECTORY.to_owned(),
            name: directory.name.clone(),
            parent: Some(
                directory
                    .parent
                    .as_deref()
                    .map_or_else(|| Model::module_id(slug), |path| Self::id(slug, path)),
            ),
            metrics: BTreeMap::new(),
            props: Some(json!({ bank::LABEL: directory.name })),
            source: None,
            traits: Values::new(),
        })
    }
}
