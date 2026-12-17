//! `coupling/hub`: a module that many depend on and that depends on many.

use egraph_core::model::graph::Severity;

use crate::bank::rules::{Code, HUB_FAN_IN, HUB_FAN_OUT, TITLE_HUB};
use crate::model::Model;
use crate::rules::{Finding, Rule, Scene, Subject};

/// Modules with at least `HUB_FAN_IN` dependents and `HUB_FAN_OUT` dependencies, counted by distinct module.
pub struct Hub;

impl Rule for Hub {
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding> {
        (0..scene.modules.len())
            .filter(|&module| scene.graph.fan_in(module) >= HUB_FAN_IN && scene.graph.fan_out(module) >= HUB_FAN_OUT)
            .map(|module| {
                let (id, anchor) = scene.named(module);
                Finding {
                    code: Code::Hub,
                    props: None,
                    severity: Severity::Warning,
                    title: format!("{TITLE_HUB}{}", scene.modules[module].1.label),
                    nodes: vec![Model::module_id(&id)],
                    subject: Subject::Module(id, anchor),
                    edges: Vec::new(),
                }
            })
            .collect()
    }
}
