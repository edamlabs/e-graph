//! The cycle family: files importing each other (`coupling/import-cycle`) and modules doing the same
//! (`coupling/cycle`). Components come from the core; here only how a dialect grades them.

use std::collections::HashSet;

use egraph_core::algo::Digraph;
use egraph_core::model::graph::Severity;

use crate::bank::rules::{Code, TITLE_CYCLE, TITLE_FILES, TITLE_IMPORT_CYCLE, TITLE_MODULES};
use crate::facts::Dialect;
use crate::model::Model;
use crate::rules::{Finding, Grade, Policy, Rule, Scene, Subject};

/// Files that import each other. A type-only import closes nothing; where load order matters, a cycle that closes
/// at load time is an error and one that closes only through a function or a branch is a warning, and a cycle of
/// load-time imports inside a deferred one is reported beside it.
pub struct ImportCycle;

/// Modules that depend on each other, by any import, type-only ones included.
pub struct Cycle;

fn grade(dialect: Option<Dialect>, of: fn(Policy) -> Grade) -> Grade {
    dialect.map_or(Grade::Eager, |dialect| of(Policy::of(dialect)))
}

fn severity(grade: Grade, eager: bool) -> Severity {
    match (grade, eager) {
        (Grade::Structural(severity), _) => severity,
        (Grade::Eager, true) => Severity::Error,
        (Grade::Eager, false) => Severity::Warning,
    }
}

impl Rule for ImportCycle {
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding> {
        let model: &Model<'_> = scene.model;
        let files = model.files();
        let mut order = (0..files.len()).collect::<Vec<_>>();
        order.sort_by(|&a, &b| files[a].0.path.cmp(&files[b].0.path));
        let mut rank = vec![0; files.len()];
        order.iter().enumerate().for_each(|(at, &file)| rank[file] = at);
        let edges = model
            .ties()
            .iter()
            .filter(|(_, tie)| tie.loads)
            .map(|(&(from, to), tie)| (rank[from], rank[to], tie.eager))
            .collect::<Vec<_>>();
        let all = Digraph::new(files.len(), edges.iter().map(|&(from, to, _)| (from, to)))
            .components()
            .cycles();
        let eager = Digraph::new(
            files.len(),
            edges
                .iter()
                .filter(|&&(.., eager)| eager)
                .map(|&(from, to, _)| (from, to)),
        )
        .components()
        .cycles();
        let (all_keys, eager_keys) = (all.iter().collect::<HashSet<_>>(), eager.iter().collect::<HashSet<_>>());
        let graded = all.iter().map(|cycle| (cycle, eager_keys.contains(cycle))).chain(
            eager
                .iter()
                .filter(|cycle| !all_keys.contains(cycle))
                .map(|cycle| (cycle, true)),
        );
        graded
            .filter_map(|(cycle, closes)| {
                let grade = grade(model.dialect(order[cycle[0]]), |policy| policy.files);
                let structural = matches!(grade, Grade::Structural(_));
                let paths = cycle
                    .iter()
                    .map(|&at| files[order[at]].0.path.clone())
                    .collect::<Vec<_>>();
                (!structural || all_keys.contains(cycle)).then(|| Finding {
                    code: Code::ImportCycle,
                    props: None,
                    severity: severity(grade, closes),
                    title: format!("{TITLE_IMPORT_CYCLE}{}{TITLE_FILES}", cycle.len()),
                    nodes: paths.iter().map(|path| Model::file_id(path)).collect(),
                    subject: Subject::Files(paths),
                    edges: Vec::new(),
                })
            })
            .collect()
    }
}

impl Rule for Cycle {
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding> {
        let all = scene.graph.components().cycles();
        let eager = Digraph::new(
            scene.modules.len(),
            scene.edges.iter().filter(|(_, tie)| tie.eager).map(|(&pair, _)| pair),
        )
        .components()
        .cycles();
        let eager_keys = eager.iter().collect::<HashSet<_>>();
        all.iter()
            .map(|cycle| {
                let grade = grade(scene.dialects[cycle[0]], |policy| policy.modules);
                Finding {
                    code: Code::Cycle,
                    props: None,
                    severity: severity(grade, eager_keys.contains(cycle)),
                    title: format!("{TITLE_CYCLE}{}{TITLE_MODULES}", cycle.len()),
                    nodes: cycle
                        .iter()
                        .map(|&module| Model::module_id(scene.modules[module].0))
                        .collect(),
                    subject: Subject::Modules(cycle.iter().map(|&module| scene.named(module)).collect()),
                    edges: Vec::new(),
                }
            })
            .collect()
    }
}
