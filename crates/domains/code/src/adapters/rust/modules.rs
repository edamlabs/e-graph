//! The module tree of a crate: the files its `mod` items reach and the names each module binds.

use std::path::Path;

use foldhash::{HashMap, HashMapExt};

use crate::adapters::Tree;
use crate::adapters::rust::scope::{Binding, Module, Project};
use crate::facts::rust::{Item, Tag};

/// Build state of a [`Project`]: the files that exist and the items each declares.
pub(crate) struct Build<'a> {
    pub(crate) tree: &'a Tree,
    pub(crate) items: &'a HashMap<&'a str, &'a [Item]>,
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

    fn walk_file(&mut self, krate: usize, module: usize, item: &Item, dir: &str, known: bool) -> Binding {
        let file = self.project.modules[module].file.clone();
        let inline = self.project.modules[module]
            .parent
            .is_some_and(|at| self.project.modules[at].file == file);
        let base = if inline { dir } else { Self::dir(&file) };
        let candidates = match &item.target {
            Some(path) => vec![Self::join(base, path)],
            None => vec![
                Self::join(dir, &format!("{}.rs", item.name)),
                Self::join(dir, &format!("{}/mod.rs", item.name)),
            ],
        };
        let found = candidates
            .into_iter()
            .filter(|path| self.tree.files.contains(path))
            .collect::<Vec<_>>();
        let [child] = found.as_slice() else {
            return Binding::Other;
        };
        match (self.walk_inside(module, child), self.items.contains_key(child.as_str())) {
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

    fn walk_bind(&mut self, krate: usize, module: usize, item: &Item, dir: &str) {
        let known = self.project.modules[module].known && item.known;
        let file = self.project.modules[module].file.clone();
        let target = item.target.as_deref().unwrap_or_default();
        let parts = target
            .trim_start_matches("::")
            .split("::")
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let binding = match item.tag {
            Tag::Function => Binding::Function(module),
            Tag::Type if known => Binding::Type(module),
            Tag::Module => {
                let chain = [item.chain.as_slice(), std::slice::from_ref(&item.name)].concat();
                let inner = Self::join(dir, &item.name);
                Binding::Module(self.walk(krate, Some(module), &file, &chain, &inner, known))
            }
            Tag::File => self.walk_file(krate, module, item, dir, known),
            Tag::Use if known => Binding::Use(parts, target.starts_with("::")),
            Tag::Glob => {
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
            .entry(item.name.clone())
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
        let items = self.items;
        items
            .get(file)
            .into_iter()
            .flat_map(|found| found.iter())
            .filter(|item| item.chain == chain)
            .for_each(|item| self.walk_bind(krate, id, item, dir));
        id
    }
}
