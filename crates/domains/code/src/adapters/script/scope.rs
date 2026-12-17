//! A JavaScript or TypeScript project: configurations read once, a specifier resolved over the tree.

use foldhash::{HashMap, HashMapExt};

use crate::adapters::script::Script;

use crate::adapters::script::config::Options;
use crate::adapters::{Link, Scope, Tree};
use crate::bank::script as bank;
use crate::facts::Facts;

/// Which family of files a resolution pass looks for: TypeScript sources first, plain scripts after.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pass {
    Typed,
    Plain,
}

/// A JavaScript or TypeScript project: configurations and package entries read once, imports resolved over the tree.
pub(crate) struct Project<'a> {
    pub(crate) tree: &'a Tree,
    pub(crate) options: HashMap<String, Options>,
    entries: HashMap<String, String>,
}

impl<'a> Project<'a> {
    /// The project of a tree: configurations and package entries read once.
    pub(crate) fn of(tree: &'a Tree) -> Self {
        let named = |name: &str| {
            tree.notes
                .keys()
                .filter(move |path| path.rsplit('/').next() == Some(name))
                .map(String::as_str)
                .collect::<Vec<_>>()
        };
        let mut options = HashMap::new();
        for path in bank::CONFIGS.iter().flat_map(|name| named(name)) {
            options
                .entry(Script::scope_dir(path).to_owned())
                .or_insert_with(|| Script::scope_config(tree, path, 0));
        }
        let entries = named(bank::PACKAGE)
            .into_iter()
            .filter_map(|path| {
                let text = tree.notes.get(path)?;
                Some((Script::scope_dir(path).to_owned(), Script::scope_entry(text)?))
            })
            .collect();
        Self { tree, options, entries }
    }

    /// The extensions tried for an original one, in a pass.
    fn resolve_extensions(original: &str, pass: Pass) -> &'static [&'static str] {
        bank::SUBSTITUTES
            .iter()
            .find(|(originals, ..)| originals.contains(&original))
            .map_or(&[][..], |(_, typed, plain)| match pass {
                Pass::Typed => typed,
                Pass::Plain => plain,
            })
    }

    /// A path split into what precedes a known extension and the extension.
    fn resolve_split(path: &str) -> Option<(&str, &str)> {
        bank::SUBSTITUTES
            .iter()
            .flat_map(|(originals, ..)| originals.iter().copied())
            .filter(|original| !original.is_empty() && path.ends_with(original))
            .max_by_key(|original| original.len())
            .map(|original| path.split_at(path.len() - original.len()))
    }

    /// The first of `stem` plus each extension tried for `original` that is in the tree.
    fn resolve_try(&self, stem: &str, original: &str, pass: Pass) -> Option<String> {
        Self::resolve_extensions(original, pass)
            .iter()
            .map(|extension| format!("{stem}{extension}"))
            .find(|path| self.tree.files.contains(path))
    }

    /// The file a path names: with its extension replaced (`./a.js` for `a.ts`), then with one added.
    fn resolve_file(&self, path: &str, pass: Pass) -> Option<String> {
        Self::resolve_split(path)
            .and_then(|(stem, original)| self.resolve_try(stem, original, pass))
            .or_else(|| self.resolve_try(path, "", pass))
    }

    /// Whether an existing file is of the pass's family.
    fn resolve_family(path: &str, pass: Pass) -> bool {
        Self::resolve_split(path).is_some_and(|(_, original)| {
            bank::SUBSTITUTES.iter().any(|(originals, typed, plain)| {
                originals.contains(&original)
                    && match pass {
                        Pass::Typed => typed.iter().any(|e| path.ends_with(e)),
                        Pass::Plain => plain.iter().any(|e| path.ends_with(e)),
                    }
            })
        })
    }

    /// The entry a directory's package names, then its index.
    fn resolve_directory(&self, dir: &str, pass: Pass) -> Option<String> {
        let named = self
            .entries
            .get(dir)
            .and_then(|entry| Script::scope_join(dir, entry))
            .and_then(|entry| {
                Some(entry.clone())
                    .filter(|path| self.tree.files.contains(path) && Self::resolve_family(path, pass))
                    .or_else(|| self.resolve_file(&entry, pass))
                    .or_else(|| self.resolve_index(&entry, pass))
            });
        named.or_else(|| self.resolve_index(dir, pass))
    }

    fn resolve_index(&self, dir: &str, pass: Pass) -> Option<String> {
        let index = Script::scope_join(dir, bank::INDEX)?;
        self.resolve_file(&index, pass)
    }

    /// A candidate path as a file, else as a directory.
    fn resolve_load(&self, candidate: &str, directory: bool, pass: Pass) -> Option<String> {
        (!directory)
            .then(|| self.resolve_file(candidate, pass))
            .flatten()
            .or_else(|| self.resolve_directory(candidate, pass))
    }

    /// The pattern a specifier matches: an exact one, else the longest prefix among the starred.
    fn resolve_pattern<'p>(patterns: &'p [(String, Vec<String>)], specifier: &str) -> Option<(&'p [String], String)> {
        patterns
            .iter()
            .find(|(pattern, _)| pattern == specifier)
            .map(|(_, targets)| (targets.as_slice(), String::new()))
            .or_else(|| {
                patterns
                    .iter()
                    .filter_map(|(pattern, targets)| {
                        let (prefix, suffix) = pattern.split_once('*')?;
                        let middle = specifier
                            .strip_prefix(prefix)
                            .and_then(|rest| rest.strip_suffix(suffix))?;
                        Some((prefix.len(), targets.as_slice(), middle.to_owned()))
                    })
                    .max_by_key(|(prefix, ..)| *prefix)
                    .map(|(_, targets, middle)| (targets, middle))
            })
    }

    /// A bare specifier through the nearest configuration: `paths`, then `baseUrl`.
    fn resolve_bare(&self, specifier: &str, from: &str, pass: Pass) -> Option<String> {
        let options = std::iter::successors(Some(Script::scope_dir(from)), |dir| {
            (!dir.is_empty()).then(|| Script::scope_dir(dir))
        })
        .find_map(|dir| self.options.get(dir))?;
        let through_paths = options.paths.as_ref().and_then(|(dir, patterns)| {
            let (targets, middle) = Self::resolve_pattern(patterns, specifier)?;
            let base = options.base.as_deref().unwrap_or(dir);
            targets.iter().find_map(|target| {
                let path = Script::scope_join(base, &target.replacen('*', &middle, 1))?;
                self.resolve_load(&path, target.ends_with('/'), pass)
            })
        });
        through_paths.or_else(|| {
            let base = options.base.as_deref()?;
            self.resolve_load(&Script::scope_join(base, specifier)?, false, pass)
        })
    }

    fn resolve_pass(&self, specifier: &str, from: &str, pass: Pass) -> Option<String> {
        let relative = specifier.starts_with("./") || specifier.starts_with("../") || [".", ".."].contains(&specifier);
        if !relative {
            return self.resolve_bare(specifier, from, pass);
        }
        let candidate = Script::scope_join(Script::scope_dir(from), specifier)?;
        let directory = specifier.ends_with(['/', '.']);
        self.resolve_load(&candidate, directory, pass)
    }
}

impl Scope for Project<'_> {
    fn module(&self, path: &str) -> Option<(String, String)> {
        Script::scope_source(path).map(|key| (key.to_owned(), key.to_owned()))
    }

    /// The one file each specifier names, trying TypeScript sources before plain scripts.
    fn resolve(&self, facts: &Facts, from: &str) -> Vec<Link> {
        facts
            .imports
            .iter()
            .filter_map(|import| {
                [Pass::Typed, Pass::Plain]
                    .into_iter()
                    .find_map(|pass| self.resolve_pass(&import.module, from, pass))
                    .map(|to| Link {
                        to,
                        flags: import.flags,
                    })
            })
            .collect()
    }
}
