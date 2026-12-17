//! `coupling/internal-leak`: other modules importing a module's own files instead of going through its entry.

use std::collections::BTreeSet;

use egraph_core::model::graph::Severity;

use crate::bank::rules::{Code, ENTRIES, LEAK_FILES, TITLE_LEAK, VENDORED};
use crate::model::Model;
use crate::rules::{Finding, Policy, Rule, Scene, Subject};

/// A module with imports from others that land past its entry. With an entry (an index, a package initializer) any
/// such import counts; without one, the others must reach `LEAK_FILES` of its files. Vendored code is not judged,
/// nor are the dialects without an entry convention. It is info: deep imports are a deliberate style in many
/// ecosystems.
pub struct Leak;

impl Leak {
    /// The files of module `at` that are its entry: a conventional name, directly in the module's directory.
    fn run_entries(scene: &Scene<'_, '_>, at: usize) -> BTreeSet<usize> {
        let module = scene.modules[at].1;
        let first = scene.modules[..at]
            .iter()
            .map(|(_, before)| before.files.len())
            .sum::<usize>();
        module
            .files
            .iter()
            .enumerate()
            .filter(|(_, (source, _))| {
                let (dir, name) = source.path.rsplit_once('/').unwrap_or(("", &source.path));
                ENTRIES.contains(&name) && dir == module.name
            })
            .map(|(offset, _)| first + offset)
            .collect()
    }
}

impl Rule for Leak {
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding> {
        let model = scene.model;
        let (files, homes) = (model.files(), model.homes());
        let mut reached = vec![Vec::new(); scene.modules.len()];
        model
            .ties()
            .keys()
            .filter(|&&(from, to)| homes[from] != homes[to])
            .for_each(|&(from, to)| reached[homes[to]].push((from, to)));
        (0..scene.modules.len())
            .filter(|&at| scene.dialects[at].is_some_and(|dialect| Policy::of(dialect).leaks))
            .filter_map(|at| {
                let entries = Self::run_entries(scene, at);
                let past = reached[at]
                    .iter()
                    .filter(|(_, to)| !entries.contains(to))
                    .collect::<Vec<_>>();
                let internal = past.iter().map(|&&(_, to)| to).collect::<BTreeSet<_>>();
                let (id, anchor) = scene.named(at);
                let vendored = scene.modules[at].1.name.split('/').any(|part| VENDORED.contains(&part));
                let judged = !past.is_empty() && (!entries.is_empty() || internal.len() >= LEAK_FILES) && !vendored;
                judged.then(|| {
                    let imports = past
                        .iter()
                        .map(|&&(from, to)| (files[from].0.path.as_str(), files[to].0.path.as_str()))
                        .collect::<BTreeSet<_>>();
                    Finding {
                        code: Code::InternalLeak,
                        props: None,
                        severity: Severity::Info,
                        title: format!("{TITLE_LEAK}{}", scene.modules[at].1.label),
                        nodes: vec![Model::module_id(&id)],
                        edges: imports
                            .into_iter()
                            .map(|(from, to)| [Model::file_id(from), Model::file_id(to)])
                            .collect(),
                        subject: Subject::Module(id, anchor),
                    }
                })
            })
            .collect()
    }
}
