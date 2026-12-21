//! `coupling/concentration`: too much of the project in one module, hanging off it, or in one file.

use kernel::algo::components::scc;
use kernel::algo::traversal::reach;
use kernel::model::graph::Severity;

use crate::bank::rules::{Code, FILE_LINES, MIN_MODULES, REACH_SHARE, SIZE_SHARE, TITLE_CONCENTRATION, TITLE_LARGE};
use crate::model::Model;
use crate::rules::{Finding, Rule, Scene, Subject};

/// A module that at least `REACH_SHARE` of the others reach, or that holds at least `SIZE_SHARE` of the lines, when
/// there are modules enough to compare; and any file of `FILE_LINES` lines or more. High reach alone in a module
/// that depends on nothing is a shared kernel, which is only info.
pub struct Concentration;

fn share(part: usize, whole: usize) -> f64 {
    let count = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    count(part) / count(whole)
}

impl Concentration {
    fn run_modules(scene: &Scene<'_, '_>) -> Vec<Finding> {
        let count = scene.modules.len();
        let reach = reach(&scene.graph, &scc(&scene.graph));
        let loc = scene
            .modules
            .iter()
            .map(|(_, module)| module.files.iter().map(|(_, facts)| facts.loc as usize).sum::<usize>())
            .collect::<Vec<_>>();
        let total = loc.iter().sum::<usize>();
        (0..count)
            .filter_map(|module| {
                let reaches = share(reach[module], count - 1) >= REACH_SHARE;
                let large = total > 0 && share(loc[module], total) >= SIZE_SHARE;
                let kernel = reaches && !large && scene.graph.fan_out(module) == 0;
                (reaches || large).then(|| {
                    let (id, anchor) = scene.named(module);
                    Finding {
                        code: Code::Concentration,
                        props: None,
                        severity: [Severity::Warning, Severity::Info][usize::from(kernel)],
                        title: format!("{TITLE_CONCENTRATION}{}", scene.modules[module].1.label),
                        nodes: vec![Model::module_id(&id)],
                        subject: Subject::Module(id, anchor),
                        edges: Vec::new(),
                    }
                })
            })
            .collect()
    }

    fn run_files(scene: &Scene<'_, '_>) -> Vec<Finding> {
        scene
            .model
            .files()
            .iter()
            .filter(|(_, facts)| facts.loc >= FILE_LINES)
            .map(|(source, _)| Finding {
                code: Code::Concentration,
                props: None,
                severity: Severity::Warning,
                title: format!(
                    "{TITLE_LARGE}{}",
                    source.path.rsplit('/').next().unwrap_or(&source.path)
                ),
                nodes: vec![Model::file_id(&source.path)],
                subject: Subject::File(source.path.clone()),
                edges: Vec::new(),
            })
            .collect()
    }
}

impl Rule for Concentration {
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding> {
        let modules = if scene.modules.len() >= MIN_MODULES {
            Self::run_modules(scene)
        } else {
            Vec::new()
        };
        modules.into_iter().chain(Self::run_files(scene)).collect()
    }
}
