//! Python, parsed by `ruff_python_parser`. Functions, measures and import resolution follow Archify's Python
//! adapter (`extract/py/{facts,collect}.ts`, `extract/py/index.mjs` @ 694919b8) so the two graphs compare.

pub mod collect;
pub mod intrinsics;
pub mod measure;

use engine::Source;
use ruff_python_ast::PySourceType;
use ruff_python_ast::visitor::Visitor;

use crate::adapters::python::collect::Collect;
use crate::adapters::python::measure::Lines;
use crate::adapters::{Entry, Language, Link, Scope, Tree};
use crate::bank::python as bank;
use crate::bank::traits;
use crate::facts::{Dialect, Facts, Flags, Import};

/// The Python language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Python;

/// Where a dotted name lands: a file, or the directories of a namespace package.
struct Target {
    file: Option<String>,
    dirs: Vec<String>,
}

impl Python {
    /// Lines as Python's `splitlines` counts them.
    fn parse_loc(text: &str) -> u32 {
        let breaks = |c: char| {
            matches!(
                c,
                '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
        };
        let pairs = text.matches("\r\n").count();
        let lines = text.chars().filter(|&c| breaks(c)).count() - pairs + 1 - usize::from(text.ends_with(breaks));
        u32::try_from(lines * usize::from(!text.is_empty())).unwrap_or(u32::MAX)
    }

    fn resolve_join(parent: &str, part: &str) -> String {
        [parent, part]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("/")
    }

    fn resolve_package(dir: &str, tree: &Tree) -> Option<String> {
        Some(Self::resolve_join(dir, bank::INIT)).filter(|init| tree.files.contains(init))
    }

    /// Each part resolved before its children: a regular package confines the search, a module ends it.
    fn resolve_dotted(dotted: &str, search: &[String], tree: &Tree) -> Option<Target> {
        dotted.split('.').try_fold(
            Target {
                file: None,
                dirs: search.to_vec(),
            },
            |at, part| {
                let mut portions = Vec::new();
                let hit = at.dirs.iter().find_map(|parent| {
                    let dir = Self::resolve_join(parent, part);
                    let module = format!("{dir}.{}", bank::EXTENSION);
                    match (Self::resolve_package(&dir, tree), tree.files.contains(&module)) {
                        (Some(init), _) => Some(Target {
                            file: Some(init),
                            dirs: vec![dir],
                        }),
                        (None, true) => Some(Target {
                            file: Some(module),
                            dirs: Vec::new(),
                        }),
                        (None, false) => {
                            tree.dirs.contains(&dir).then(|| portions.push(dir));
                            None
                        }
                    }
                });
                hit.or_else(|| {
                    (!portions.is_empty()).then_some(Target {
                        file: None,
                        dirs: portions,
                    })
                })
            },
        )
    }

    /// The directory a relative import starts from, or `None` when it leaves the tree.
    fn resolve_base(import: &Import, from: &str, tree: &Tree) -> Option<String> {
        let dirs = from.split('/').rev().skip(1).collect::<Vec<_>>();
        let rooted = tree.files.contains(bank::INIT);
        let bare_src = !rooted
            && dirs.last() == Some(&bank::SRC)
            && !tree.files.contains(&Self::resolve_join(bank::SRC, bank::INIT));
        let depth = dirs.len() + usize::from(rooted) - usize::from(bare_src);
        let up = import.level as usize - 1;
        (import.level as usize <= depth && up <= dirs.len())
            .then(|| dirs.iter().skip(up).rev().copied().collect::<Vec<_>>().join("/"))
    }

    /// A namespace package may have portions under both search roots.
    fn resolve_search(base: &str, tree: &Tree) -> Vec<String> {
        let own = || vec![base.to_owned()];
        let plain = base.is_empty() || tree.files.contains(bank::INIT) || Self::resolve_package(base, tree).is_some();
        let parts = base
            .strip_prefix(bank::SRC_DIR)
            .filter(|_| !tree.files.contains(&Self::resolve_join(bank::SRC, bank::INIT)))
            .unwrap_or(base);
        match (plain, parts.is_empty() || parts == bank::SRC) {
            (true, _) | (_, true) => own(),
            _ => Self::resolve_dotted(&parts.replace('/', "."), &[String::new(), bank::SRC.to_owned()], tree)
                .filter(|target| target.file.is_none() && target.dirs.iter().any(|d| d == base))
                .map_or_else(own, |target| target.dirs),
        }
    }

    /// The files the import statement itself names.
    fn resolve_declared(import: &Import, from: &str, tree: &Tree) -> Vec<String> {
        let base = match import.level {
            0 => None,
            _ => match Self::resolve_base(import, from, tree) {
                Some(base) => Some(base),
                None => return Vec::new(),
            },
        };
        let search = base.as_deref().map_or_else(
            || vec![String::new(), bank::SRC.to_owned()],
            |b| Self::resolve_search(b, tree),
        );
        let target = match (import.module.is_empty(), &base) {
            (true, None) => return Vec::new(),
            (true, Some(base)) => Some(Target {
                file: Self::resolve_package(base, tree),
                dirs: search,
            }),
            (false, _) => Self::resolve_dotted(&import.module, &search, tree),
        };
        let Some(target) = target else { return Vec::new() };
        let named = import.names.first().is_some_and(|name| name != "*");
        let submodules = || {
            import
                .names
                .iter()
                .filter_map(|name| Self::resolve_dotted(name, &target.dirs, tree).and_then(|t| t.file))
        };
        match &target.file {
            None if named => submodules().collect(),
            None => Vec::new(),
            Some(file) if !file.ends_with(bank::INIT) || !named => vec![file.clone()],
            Some(file) => {
                let found = submodules().collect::<Vec<_>>();
                let whole = found.len() < import.names.len() || found.is_empty();
                whole.then(|| file.clone()).into_iter().chain(found).collect()
            }
        }
    }
}

impl Language for Python {
    fn name(&self, _path: &str) -> &'static str {
        traits::PYTHON
    }

    fn extensions(&self) -> &'static [&'static str] {
        &[bank::EXTENSION]
    }

    fn dialect(&self) -> Dialect {
        Dialect::Python
    }

    fn parse(&self, source: &Source) -> Facts {
        let parsed = ruff_python_parser::parse_unchecked_source(&source.text, PySourceType::Python);
        let body = &parsed.syntax().body;
        let lines = Lines::of(&source.text);
        let mut collect = Collect::of(&lines, Self::parse_loc(&source.text), body);
        collect.visit_body(body);
        collect.into_facts()
    }

    fn scope<'a>(&'a self, tree: &'a Tree, _files: &'a [&'a Entry]) -> Box<dyn Scope + 'a> {
        Box::new(Project { tree })
    }
}

/// A Python project: its imports resolve against the tree alone.
struct Project<'a> {
    tree: &'a Tree,
}

impl Project<'_> {
    /// The named files, plus the `__init__.py` of every package above them that the importer is not inside: those
    /// are implicit, and run as the import does.
    fn resolve_import(&self, import: &Import, from: &str) -> Vec<Link> {
        let tree = self.tree;
        let declared = Python::resolve_declared(import, from, tree);
        let mut seen = declared.clone();
        for to in &declared {
            for (at, _) in to.match_indices('/') {
                let init = format!("{}/{}", &to[..at], bank::INIT);
                let fresh = !from.starts_with(&to[..=at]) && tree.files.contains(&init) && !seen.contains(&init);
                fresh.then(|| seen.push(init));
            }
        }
        let implicit = Flags {
            implicit: true,
            ..import.flags
        };
        seen.into_iter()
            .map(|to| {
                let flags = if declared.contains(&to) { import.flags } else { implicit };
                Link { to, flags }
            })
            .collect()
    }
}

impl Scope for Project<'_> {
    fn resolve(&self, facts: &Facts, from: &str) -> Vec<Link> {
        facts
            .imports
            .iter()
            .flat_map(|import| self.resolve_import(import, from))
            .collect()
    }
}

#[cfg(test)]
mod tests;
