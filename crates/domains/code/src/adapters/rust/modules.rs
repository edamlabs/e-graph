//! The module tree of a crate: the files its `mod` items reach and the names each module binds.

use std::path::Path;

use foldhash::{HashMap, HashMapExt};

use crate::adapters::Tree;
use crate::adapters::rust::scope::{Binding, Module, Project, Record};
use crate::bank::rust as bank;

/// Build state of a [`Project`]: the files that exist and the records of each.
pub(crate) struct Build<'a> {
    pub(crate) tree: &'a Tree,
    pub(crate) records: &'a HashMap<&'a str, Vec<Record>>,
    pub(crate) project: Project,
}

impl Build<'_> {
    pub(crate) fn join(parent: &str, part: &str) -> String {
        let joined = [parent, part]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("/");
        joined
            .split('/')
            .try_fold(Vec::new(), |mut out: Vec<&str>, step| match step {
                "" | "." => Some(out),
                ".." => out.pop().map(|_| out),
                step => {
                    out.push(step);
                    Some(out)
                }
            })
            .map_or_else(|| "<outside>".to_owned(), |out| out.join("/"))
    }

    pub(crate) fn dir(file: &str) -> &str {
        file.rsplit_once('/').map_or("", |(dir, _)| dir)
    }

    /// The directory above one, `None` above the root.
    pub(crate) fn up(dir: &str) -> Option<&str> {
        (!dir.is_empty()).then(|| dir.rsplit_once('/').map_or("", |(up, _)| up))
    }

    pub(crate) fn key(krate: usize, file: &str, chain: &[String]) -> String {
        format!("{krate}|{file}|{}", chain.join("::"))
    }

    /// Whether a file is that of `module` or of a module above it.
    fn walk_inside(&self, module: usize, file: &str) -> bool {
        std::iter::successors(Some(module), |&at| self.project.modules[at].parent)
            .any(|at| self.project.modules[at].file == file)
    }

    fn walk_file(&mut self, krate: usize, module: usize, record: &Record, dir: &str, known: bool) -> Binding {
        let file = self.project.modules[module].file.clone();
        let inline = self.project.modules[module]
            .parent
            .is_some_and(|at| self.project.modules[at].file == file);
        let base = if inline { dir } else { Self::dir(&file) };
        let candidates = match &record.extra {
            Some(path) => vec![Self::join(base, path)],
            None => vec![
                Self::join(dir, &format!("{}.rs", record.name)),
                Self::join(dir, &format!("{}/mod.rs", record.name)),
            ],
        };
        let found = candidates
            .into_iter()
            .filter(|path| self.tree.files.contains(path))
            .collect::<Vec<_>>();
        let [child] = found.as_slice() else {
            return Binding::Other;
        };
        match (
            self.walk_inside(module, child),
            self.records.contains_key(child.as_str()),
        ) {
            (false, true) => {
                let stem = Path::new(child)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default();
                let own = match stem {
                    "mod" => Self::dir(child).to_owned(),
                    stem => Self::join(Self::dir(child), stem),
                };
                Binding::Module(self.walk(krate, Some(module), child, &[], &own, known))
            }
            _ => Binding::Other,
        }
    }

    fn walk_bind(&mut self, krate: usize, module: usize, record: &Record, dir: &str) {
        let known = self.project.modules[module].known && record.known;
        let file = self.project.modules[module].file.clone();
        let target = record.extra.as_deref().unwrap_or_default();
        let parts = target
            .trim_start_matches("::")
            .split("::")
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let binding = match record.tag.as_str() {
            bank::FN => Binding::Function(module),
            bank::TYPE if known => Binding::Type(module),
            bank::MOD => {
                let chain = [record.chain.as_slice(), std::slice::from_ref(&record.name)].concat();
                let inner = Self::join(dir, &record.name);
                Binding::Module(self.walk(krate, Some(module), &file, &chain, &inner, known))
            }
            bank::FILE => self.walk_file(krate, module, record, dir, known),
            bank::USE if known => Binding::Use(parts, target.starts_with("::")),
            bank::GLOB => {
                let at = &mut self.project.modules[module];
                if known {
                    at.globs.push(parts);
                } else {
                    at.uncertain = true;
                }
                return;
            }
            _ => Binding::Other,
        };
        self.project.modules[module]
            .bindings
            .entry(record.name.clone())
            .or_default()
            .push(binding);
    }

    /// The module of `file` at `chain`, with every module below it.
    pub(crate) fn walk(
        &mut self,
        krate: usize,
        parent: Option<usize>,
        file: &str,
        chain: &[String],
        dir: &str,
        known: bool,
    ) -> usize {
        let id = self.project.modules.len();
        self.project.modules.push(Module {
            krate,
            file: file.to_owned(),
            parent,
            known,
            bindings: HashMap::new(),
            globs: Vec::new(),
            uncertain: false,
        });
        self.project.index.insert(Self::key(krate, file, chain), id);
        let owners = self.project.owners.entry(file.to_owned()).or_default();
        if !owners.contains(&krate) {
            owners.push(krate);
        }
        let records = self.records;
        records
            .get(file)
            .into_iter()
            .flatten()
            .filter(|record| record.chain == chain)
            .for_each(|record| self.walk_bind(krate, id, record, dir));
        id
    }
}
