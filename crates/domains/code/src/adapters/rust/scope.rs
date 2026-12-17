//! A Rust project read as a whole: the crates, their module trees, and where each `use` lands.

use foldhash::HashMap;

use crate::adapters::rust::modules::Build;
use crate::adapters::{Entry, Scope, Tree};
use crate::bank::rust as bank;
use crate::facts::Import;

/// A declared record of a file, decoded.
pub(crate) struct Record {
    pub(crate) tag: String,
    pub(crate) known: bool,
    pub(crate) chain: Vec<String>,
    pub(crate) name: String,
    pub(crate) extra: Option<String>,
}

impl Record {
    pub(crate) fn of(line: &str) -> Option<Self> {
        let mut parts = line.splitn(4, ' ');
        let (tag, known, path) = (parts.next()?, parts.next()?, parts.next()?);
        let mut chain = path.split("::").map(str::to_owned).collect::<Vec<_>>();
        let name = chain.pop()?;
        Some(Self {
            tag: tag.to_owned(),
            known: known == "1",
            chain,
            name,
            extra: parts.next().map(str::to_owned),
        })
    }
}

/// What a name stands for inside a module.
#[derive(Debug, Clone)]
pub(crate) enum Binding {
    Function(usize),
    Module(usize),
    Type(usize),
    Use(Vec<String>, bool),
    Other,
}

/// A module of a crate: the file it lives in, and the names it binds.
#[derive(Debug)]
pub(crate) struct Module {
    pub(crate) krate: usize,
    pub(crate) file: String,
    pub(crate) parent: Option<usize>,
    pub(crate) known: bool,
    pub(crate) bindings: HashMap<String, Vec<Binding>>,
    pub(crate) globs: Vec<Vec<String>>,
    pub(crate) uncertain: bool,
}

/// A Cargo target that is read: its key, its root file, the crates it can name and its root module.
#[derive(Debug)]
pub(crate) struct Crate {
    pub(crate) key: String,
    pub(crate) file: String,
    pub(crate) deps: HashMap<String, usize>,
    pub(crate) root: Option<usize>,
}

/// The crates of a tree and their module trees, built once per scan.
#[derive(Debug, Default)]
pub(crate) struct Project {
    pub(crate) crates: Vec<Crate>,
    pub(crate) modules: Vec<Module>,
    pub(crate) index: HashMap<String, usize>,
    pub(crate) owners: HashMap<String, Vec<usize>>,
}

impl Project {
    pub(crate) fn of(tree: &Tree, files: &[&Entry]) -> Self {
        let records = files
            .iter()
            .map(|entry| {
                let found = entry.1.declares.iter().filter_map(|line| Record::of(line));
                (entry.0.path.as_str(), found.collect::<Vec<_>>())
            })
            .collect::<HashMap<_, _>>();
        let mut manifests = tree
            .notes
            .iter()
            .filter(|(path, _)| path.rsplit('/').next() == Some(bank::MANIFEST))
            .filter_map(|(path, text)| Some((path.as_str(), text.parse::<toml::Table>().ok()?)))
            .collect::<Vec<_>>();
        manifests.sort_by(|a, b| a.0.cmp(b.0));
        let mut build = Build {
            tree,
            records: &records,
            project: Self::default(),
        };
        build.targets(&manifests);
        for at in 0..build.project.crates.len() {
            let file = build.project.crates[at].file.clone();
            let root = records
                .contains_key(file.as_str())
                .then(|| build.walk(at, None, &file, &[], Build::dir(&file), true));
            build.project.crates[at].root = root;
        }
        build.project
    }

    fn resolve_follow(&self, module: usize, binding: &Binding, depth: usize) -> Option<Binding> {
        match binding {
            Binding::Use(parts, absolute) => self.resolve_path(module, parts, *absolute, depth),
            other => Some(other.clone()),
        }
    }

    fn resolve_lookup(&self, module: usize, name: &str, depth: usize) -> Option<Binding> {
        let at = &self.modules[module];
        match (depth > 32, at.bindings.get(name).map(Vec::as_slice)) {
            (true, _) => None,
            (_, Some([only])) => self.resolve_follow(module, only, depth + 1),
            (_, Some(_)) => None,
            _ if at.uncertain => Some(Binding::Other),
            _ => {
                let found = at
                    .globs
                    .iter()
                    .filter_map(|glob| match self.resolve_path(module, glob, false, depth + 1) {
                        Some(Binding::Module(other)) => self.resolve_lookup(other, name, depth + 1),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                match found.as_slice() {
                    [one] => Some(one.clone()),
                    _ => None,
                }
            }
        }
    }

    /// What a path written inside `module` stands for.
    fn resolve_path(&self, module: usize, parts: &[String], absolute: bool, depth: usize) -> Option<Binding> {
        let first = parts.first()?;
        let krate = self.modules[module].krate;
        let root = self.crates[krate].root?;
        let (start, rest) = match first.as_str() {
            "crate" => (Binding::Module(root), &parts[1..]),
            "self" => (Binding::Module(module), &parts[1..]),
            "super" => {
                let up = parts.iter().take_while(|part| *part == "super").count();
                let at = (0..up).try_fold(module, |at, _| self.modules[at].parent)?;
                (Binding::Module(at), &parts[up..])
            }
            name => {
                let origin = if absolute { root } else { module };
                let found = match self.resolve_lookup(origin, name, depth + 1) {
                    Some(found) => found,
                    None if self.modules[origin].bindings.contains_key(name) => return None,
                    None => Binding::Module(self.crates[*self.crates[krate].deps.get(name)?].root?),
                };
                (found, &parts[1..])
            }
        };
        rest.iter().try_fold(start, |current, part| match current {
            Binding::Module(at) => self.resolve_lookup(at, part, depth + 1),
            _ => None,
        })
    }

    /// The file a binding is defined in, for the kinds an import of that level lands on.
    fn resolve_file(&self, binding: Option<Binding>, level: u32) -> Option<String> {
        match (binding?, level) {
            (Binding::Function(at) | Binding::Module(at), _) | (Binding::Type(at), bank::LEVEL_USE) => {
                Some(self.modules[at].file.clone())
            }
            _ => None,
        }
    }

    fn resolve_import(&self, import: &Import, module: usize, from: &str) -> Option<String> {
        let target = import.module.as_str();
        match import.level {
            bank::LEVEL_MOD => self.modules[module]
                .bindings
                .get(target)?
                .iter()
                .find_map(|binding| match binding {
                    Binding::Module(child) if self.modules[*child].file != from => {
                        Some(self.modules[*child].file.clone())
                    }
                    _ => None,
                }),
            level => {
                let parts = target
                    .trim_start_matches("::")
                    .split("::")
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let live = level == bank::LEVEL_BODY || self.modules[module].known;
                let binding = live
                    .then(|| self.resolve_path(module, &parts, target.starts_with("::"), 0))
                    .flatten();
                self.resolve_file(binding, level)
            }
        }
    }
}

impl Scope for Project {
    fn module(&self, path: &str) -> Option<(String, String)> {
        let owners = self.owners.get(path)?;
        let key = match owners.as_slice() {
            [one] => self.crates[*one].key.clone(),
            _ => format!("{}{path}", bank::SHARED),
        };
        let label = key
            .strip_prefix(bank::KEY)
            .unwrap_or(&key)
            .rsplit('/')
            .next()
            .unwrap_or(&key)
            .to_owned();
        Some((key, label))
    }

    fn keeps(&self, path: &str) -> bool {
        self.crates.is_empty() || self.owners.contains_key(path)
    }

    fn resolve(&self, import: &Import, from: &str) -> Vec<String> {
        self.owners
            .get(from)
            .into_iter()
            .flatten()
            .filter_map(|&krate| self.index.get(&Build::key(krate, from, &import.names)))
            .filter_map(|&module| self.resolve_import(import, module, from))
            .collect()
    }
}
