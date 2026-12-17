//! The code model: files grouped into modules, imports resolved to file edges — Archify's grouping
//! (`graphs/module.mjs` @ 694919b8): directory depth, refined by package boundaries, root files alone.

use std::collections::{BTreeMap, BTreeSet};

use egraph_core::model::graph::{self, Edge, Graph, Node};
use egraph_engine::Harvest;
use foldhash::{HashMap, HashSet};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde_json::json;

use crate::adapters::{self, Entry, Language, Scope, Tree};
use crate::bank;
use crate::facts::Facts;

/// What a file is to the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Source,
    Test,
    Generated,
}

/// The domain's globs, compiled once.
#[derive(Debug)]
pub struct Select {
    exclude: GlobSet,
    test: GlobSet,
    generated: GlobSet,
}

impl Select {
    fn of_set(patterns: &[&str]) -> GlobSet {
        let mut builder = GlobSetBuilder::new();
        patterns
            .iter()
            .filter_map(|pattern| Glob::new(pattern).ok())
            .for_each(|glob| {
                builder.add(glob);
            });
        builder.build().unwrap_or_else(|_| GlobSet::empty())
    }

    /// The selection of the bank.
    #[must_use]
    pub fn of() -> Self {
        Self {
            exclude: Self::of_set(bank::EXCLUDE),
            test: Self::of_set(bank::TEST),
            generated: Self::of_set(bank::GENERATED),
        }
    }

    /// Whether a path, or a directory written with its trailing `/`, is left out.
    #[must_use]
    pub fn excluded(&self, path: &str) -> bool {
        self.exclude.is_match(path)
    }

    /// Test wins over generated, generated over source.
    #[must_use]
    pub fn kind(&self, path: &str) -> Kind {
        match (self.test.is_match(path), self.generated.is_match(path)) {
            (true, _) => Kind::Test,
            (_, true) => Kind::Generated,
            _ => Kind::Source,
        }
    }
}

fn model_dir(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The module key of a file: its own path at the root, else its directory cut to depth, lifted to the
/// nearest package boundary at or above the cut.
fn model_key(path: &str, boundaries: &HashSet<&str>) -> String {
    let dir = model_dir(path);
    let cut = dir
        .match_indices('/')
        .nth(bank::DEPTH - 1)
        .map_or(dir, |(at, _)| &dir[..at]);
    let lifted = std::iter::successors(Some(cut), |at| (!at.is_empty()).then(|| model_dir(at)))
        .find(|at| boundaries.contains(at));
    match dir {
        "" => format!("file:{path}"),
        _ => lifted.unwrap_or(cut).to_owned(),
    }
}

/// The id slug of a module name; the module of a root file is named by its file, without the extension.
fn model_slug(name: &str, file: bool) -> String {
    let base = match (file, name.rsplit_once('.')) {
        (true, Some((stem, _))) => stem,
        _ => name,
    };
    let slug = base
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    match slug.chars().next() {
        None => "module".to_owned(),
        Some(first) if first.is_ascii_alphanumeric() => slug,
        Some(_) => format!("module-{slug}"),
    }
}

fn model_metrics(pairs: &[(&str, u32)]) -> BTreeMap<String, f64> {
    pairs
        .iter()
        .map(|&(key, value)| (key.to_owned(), f64::from(value)))
        .collect()
}

/// A module: the key its files share, and those files in path order.
struct Module<'h> {
    /// Its name in the graph: a path, a crate, a package; empty for the module of a root file.
    name: String,
    /// Its short label.
    label: String,
    files: Vec<&'h Entry>,
}

/// The code model of a harvest: source files grouped into modules, by module id, and their import pairs.
pub struct Model<'h> {
    modules: BTreeMap<String, Module<'h>>,
    /// Every source file, module by module: the order file and function indices follow.
    ordered: Vec<&'h Entry>,
    /// Pairs of distinct source files, as indices into `ordered`, joined by at least one resolved import.
    pairs: BTreeSet<(usize, usize)>,
}

impl<'h> Model<'h> {
    fn of_boundaries(harvest: &'h Harvest<Facts>) -> HashSet<&'h str> {
        let marked = |path: &&str| {
            path.rsplit('/')
                .next()
                .is_some_and(|name| bank::MARKERS.contains(&name))
        };
        harvest
            .notes
            .iter()
            .chain(harvest.parsed.iter().map(|(source, _)| source))
            .map(|source| source.path.as_str())
            .filter(marked)
            .map(model_dir)
            .filter(|dir| !dir.is_empty())
            .collect()
    }

    /// Name and label of a file's module: its language's own rule first, the directory rule otherwise.
    fn of_module(path: &str, scope: Option<&dyn Scope>, boundaries: &HashSet<&str>) -> (String, String) {
        scope.and_then(|scope| scope.module(path)).unwrap_or_else(|| {
            let key = model_key(path, boundaries);
            key.strip_prefix("file:")
                .map_or_else(|| (key.clone(), key.clone()), |file| (String::new(), file.to_owned()))
        })
    }

    /// Every module's label: the fewest trailing `/` segments of its name (a root file's: its file name) that no
    /// other module shares — Archify's `moduleLabels` (`overlay/atlas.mjs` @ 694919b8), whose labels break the core's
    /// growth ties.
    fn of_labels(modules: &mut BTreeMap<String, Module<'h>>) {
        let paths = modules
            .values()
            .map(|module| match module.name.as_str() {
                "" => module.label.clone(),
                name => name.to_owned(),
            })
            .collect::<Vec<_>>();
        let tail = |path: &str, cut: Option<usize>| cut.map_or(path, |at| &path[at + 1..]).to_owned();
        let mut labels: Vec<Option<String>> = vec![None; paths.len()];
        let mut open = paths
            .iter()
            .enumerate()
            .map(|(i, path)| (i, path.rfind('/')))
            .collect::<Vec<_>>();
        while !open.is_empty() {
            let mut counts: HashMap<String, usize> = HashMap::default();
            for &(i, cut) in &open {
                *counts.entry(tail(&paths[i], cut)).or_default() += 1;
            }
            open.retain(|&(i, cut)| {
                let at = tail(&paths[i], cut);
                let settled = match (counts[&at], cut) {
                    (1, _) => Some(at),
                    (_, None) => Some(paths[i].clone()),
                    _ => None,
                };
                labels[i] = settled;
                labels[i].is_none()
            });
            for (i, cut) in &mut open {
                *cut = cut.filter(|&at| at > 0).and_then(|at| paths[*i][..at].rfind('/'));
            }
        }
        modules
            .values_mut()
            .zip(labels)
            .for_each(|(module, label)| module.label = label.unwrap_or_default());
    }

    /// The model of a harvest under a selection.
    #[must_use]
    pub fn of(harvest: &'h Harvest<Facts>, select: &Select) -> Self {
        let tree = Tree::of(
            harvest.parsed.iter().map(|(source, _)| source.path.as_str()),
            &harvest.notes,
        );
        let mut spoken: Vec<(&'static dyn Language, Vec<&'h Entry>)> = Vec::new();
        for entry in &harvest.parsed {
            let Some(language) = adapters::of(&entry.0.path) else {
                continue;
            };
            match spoken.iter_mut().find(|(known, _)| std::ptr::addr_eq(*known, language)) {
                Some((_, files)) => files.push(entry),
                None => spoken.push((language, vec![entry])),
            }
        }
        let scopes = spoken
            .iter()
            .map(|(language, files)| (*language, language.scope(&tree, files)))
            .collect::<Vec<_>>();
        let scope = |path: &str| {
            let language = adapters::of(path)?;
            scopes
                .iter()
                .find(|(known, _)| std::ptr::addr_eq(*known, language))
                .map(|(_, scope)| scope.as_ref())
        };
        let boundaries = Self::of_boundaries(harvest);
        let mut modules: BTreeMap<String, Module<'h>> = BTreeMap::new();
        for entry in harvest.parsed.iter().filter(|(source, _)| {
            select.kind(&source.path) == Kind::Source && scope(&source.path).is_none_or(|s| s.keeps(&source.path))
        }) {
            let (name, label) = Self::of_module(&entry.0.path, scope(&entry.0.path), &boundaries);
            let slug = model_slug(if name.is_empty() { &label } else { &name }, name.is_empty());
            let module = modules.entry(slug).or_insert_with(|| Module {
                name,
                label,
                files: Vec::new(),
            });
            module.files.push(entry);
        }
        Self::of_labels(&mut modules);
        let ordered = modules
            .values()
            .flat_map(|module| module.files.iter().copied())
            .collect::<Vec<_>>();
        let index = ordered
            .iter()
            .enumerate()
            .map(|(i, (source, _))| (source.path.as_str(), i))
            .collect::<HashMap<_, _>>();
        let pairs = ordered
            .iter()
            .enumerate()
            .filter_map(|(from, (source, facts))| scope(&source.path).map(|scope| (from, source, facts, scope)))
            .flat_map(|(from, source, facts, scope)| {
                let index = &index;
                facts
                    .imports
                    .iter()
                    .flat_map(move |import| scope.resolve(import, &source.path))
                    .filter_map(move |to| {
                        index
                            .get(to.as_str())
                            .copied()
                            .filter(|&to| to != from)
                            .map(|to| (from, to))
                    })
            })
            .collect::<BTreeSet<_>>();
        Self {
            modules,
            ordered,
            pairs,
        }
    }

    fn graph_file(path: &str) -> String {
        format!("file:{path}")
    }

    fn graph_modules(&self) -> impl Iterator<Item = Node> + '_ {
        self.modules.iter().map(|(slug, module)| Node {
            id: format!("module:{slug}"),
            label: bank::MODULE.to_owned(),
            name: module.name.clone(),
            parent: None,
            metrics: BTreeMap::new(),
            props: Some(json!({ bank::LABEL: module.label })),
            source: None,
        })
    }

    fn graph_files(&self) -> impl Iterator<Item = Node> + '_ {
        self.modules.iter().flat_map(|(slug, module)| {
            module.files.iter().map(move |(source, facts)| Node {
                id: Self::graph_file(&source.path),
                label: bank::FILE.to_owned(),
                name: source.path.clone(),
                parent: Some(format!("module:{slug}")),
                metrics: model_metrics(&[(bank::LOC, facts.loc)]),
                props: None,
                source: Some(json!({ "uri": source.path })),
            })
        })
    }

    fn graph_functions(&self) -> impl Iterator<Item = Node> + '_ {
        let mut functions = self
            .ordered
            .iter()
            .enumerate()
            .flat_map(|(i, (source, facts))| facts.functions.iter().map(move |function| (i, source, function)))
            .collect::<Vec<_>>();
        functions.sort_by(|a, b| (a.0, a.2.line, &a.2.name).cmp(&(b.0, b.2.line, &b.2.name)));
        functions
            .into_iter()
            .enumerate()
            .map(|(i, (_, source, function))| Node {
                id: format!("function:{i:06}"),
                label: bank::FUNCTION.to_owned(),
                name: function.name.clone(),
                parent: Some(Self::graph_file(&source.path)),
                metrics: model_metrics(&[
                    (bank::COMPLEXITY, function.complexity),
                    (bank::ORDER, function.line),
                    (bank::NESTING, function.nesting),
                    (bank::LENGTH, function.end.saturating_sub(function.line) + 1),
                ]),
                props: None,
                source: Some(json!({ "uri": source.path, "range": { "line": function.line } })),
            })
    }

    /// One edge per pair of distinct source files joined by at least one resolved import.
    fn graph_edges(&self) -> Vec<Edge> {
        self.pairs
            .iter()
            .map(|&(from, to)| Edge {
                from: Self::graph_file(&self.ordered[from].0.path),
                to: Self::graph_file(&self.ordered[to].0.path),
                label: bank::IMPORTS.to_owned(),
                weight: 1.0,
                props: None,
            })
            .collect()
    }

    /// The model as the document the core reads.
    #[must_use]
    pub fn graph(&self, title: &str) -> Graph {
        Graph {
            schema: graph::SCHEMA.to_owned(),
            domain: Some("code".to_owned()),
            title: Some(title.to_owned()),
            nodes: self
                .graph_modules()
                .chain(self.graph_files())
                .chain(self.graph_functions())
                .collect(),
            edges: self.graph_edges(),
            signals: Vec::new(),
        }
    }
}
