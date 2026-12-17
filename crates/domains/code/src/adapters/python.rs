//! Python, parsed by `ruff_python_parser`. Functions, measures and import resolution follow Archify's Python
//! adapter (`extract/py/{facts,collect}.ts`, `extract/py/index.mjs` @ 694919b8) so the two graphs compare.

use egraph_engine::Source;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{BoolOp, Comprehension, ExceptHandler, Expr, MatchCase, Pattern, PySourceType, Stmt};
use ruff_text_size::{Ranged, TextSize};

use crate::adapters::{Entry, Language, Scope, Tree};
use crate::bank::python as bank;
use crate::facts::{Facts, Function, Import};

/// The Python language adapter.
#[derive(Debug, Clone, Copy)]
pub struct Python;

/// Line starts of a text, breaking on `\r\n`, `\r` and `\n`.
struct Lines(Vec<usize>);

impl Lines {
    fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let starts = bytes.iter().enumerate().filter_map(|(i, &b)| match b {
            b'\n' => Some(i + 1),
            b'\r' if bytes.get(i + 1) != Some(&b'\n') => Some(i + 1),
            _ => None,
        });
        Self(std::iter::once(0).chain(starts).collect())
    }

    /// 1-based line holding a byte offset.
    fn line(&self, at: TextSize) -> u32 {
        u32::try_from(self.0.partition_point(|&start| start <= at.to_usize())).unwrap_or(u32::MAX)
    }
}

/// Complexity and nesting of one function body; nested functions and classes are not its own.
#[derive(Default)]
struct Measure {
    complexity: u32,
    nesting: u32,
    depth: u32,
}

impl Measure {
    fn of(body: &[Stmt]) -> Self {
        let mut measure = Self {
            complexity: 1,
            ..Self::default()
        };
        measure.visit_body(body);
        measure
    }

    /// A capture or a bare wildcard matches anything: such a case adds no path.
    fn of_irrefutable(pattern: &Pattern) -> bool {
        matches!(pattern, Pattern::MatchAs(found) if found.pattern.is_none())
    }
}

impl<'a> Visitor<'a> for Measure {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let (paths, block) = match stmt {
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => return,
            Stmt::If(found) => (
                1 + found.elif_else_clauses.iter().filter(|c| c.test.is_some()).count(),
                true,
            ),
            Stmt::For(_) | Stmt::While(_) => (1, true),
            Stmt::With(_) | Stmt::Try(_) | Stmt::Match(_) => (0, true),
            _ => (0, false),
        };
        self.complexity += u32::try_from(paths).unwrap_or(u32::MAX);
        self.depth += u32::from(block);
        self.nesting = self.nesting.max(self.depth);
        visitor::walk_stmt(self, stmt);
        self.depth -= u32::from(block);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.complexity += match expr {
            Expr::If(_) => 1,
            Expr::BoolOp(found) if matches!(found.op, BoolOp::And | BoolOp::Or) => {
                u32::try_from(found.values.len().saturating_sub(1)).unwrap_or(u32::MAX)
            }
            _ => 0,
        };
        visitor::walk_expr(self, expr);
    }

    fn visit_comprehension(&mut self, comprehension: &'a Comprehension) {
        self.complexity += 1 + u32::try_from(comprehension.ifs.len()).unwrap_or(u32::MAX);
        visitor::walk_comprehension(self, comprehension);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        self.complexity += 1;
        visitor::walk_except_handler(self, handler);
    }

    fn visit_match_case(&mut self, case: &'a MatchCase) {
        self.complexity += u32::from(case.guard.is_some() || !Self::of_irrefutable(&case.pattern));
        visitor::walk_match_case(self, case);
    }
}

/// Every function and import of a module, wherever it is nested.
struct Collect<'s> {
    lines: &'s Lines,
    prefix: String,
    facts: Facts,
}

impl<'a> Visitor<'a> for Collect<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(def) => {
                let name = format!("{}{}", self.prefix, def.name.as_str());
                let measure = Measure::of(&def.body);
                self.facts.functions.push(Function {
                    line: self.lines.line(def.name.start()),
                    end: self.lines.line(def.end()),
                    complexity: measure.complexity,
                    nesting: measure.nesting,
                    name: name.clone(),
                });
                let outer = std::mem::replace(&mut self.prefix, format!("{name}.{}.", bank::LOCALS));
                self.visit_body(&def.body);
                self.prefix = outer;
            }
            Stmt::ClassDef(class) => {
                let inner = format!("{}{}.", self.prefix, class.name.as_str());
                let outer = std::mem::replace(&mut self.prefix, inner);
                visitor::walk_stmt(self, stmt);
                self.prefix = outer;
            }
            Stmt::Import(found) => self.facts.imports.extend(found.names.iter().map(|alias| Import {
                level: 0,
                module: alias.name.as_str().to_owned(),
                names: vec!["*".to_owned()],
            })),
            Stmt::ImportFrom(found) => {
                let mut names = found
                    .names
                    .iter()
                    .map(|alias| alias.name.as_str().to_owned())
                    .collect::<Vec<_>>();
                names.sort();
                self.facts.imports.push(Import {
                    level: found.level,
                    module: found
                        .module
                        .as_ref()
                        .map_or_else(String::new, |m| m.as_str().to_owned()),
                    names,
                });
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }
}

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
    fn extensions(&self) -> &'static [&'static str] {
        &[bank::EXTENSION]
    }

    fn parse(&self, source: &Source) -> Facts {
        let parsed = ruff_python_parser::parse_unchecked_source(&source.text, PySourceType::Python);
        let lines = Lines::of(&source.text);
        let facts = Facts {
            loc: Self::parse_loc(&source.text),
            ..Facts::default()
        };
        let mut collect = Collect {
            lines: &lines,
            prefix: String::new(),
            facts,
        };
        collect.visit_body(&parsed.syntax().body);
        collect.facts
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
    /// The named files, plus the `__init__.py` of every package above them that the importer is not inside.
    fn resolve_import(&self, import: &Import, from: &str) -> Vec<String> {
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
        seen
    }
}

impl Scope for Project<'_> {
    fn resolve(&self, facts: &Facts, from: &str) -> Vec<String> {
        facts
            .imports
            .iter()
            .flat_map(|import| self.resolve_import(import, from))
            .collect()
    }
}
