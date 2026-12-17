//! `complexity/function`: a function whose cyclomatic complexity or nesting reaches a level.

use std::collections::HashMap;

use egraph_core::model::graph::Severity;

use crate::bank::rules::{Code, INFO, Limits, TITLE_CALL, WARNING};
use crate::facts::Function;
use crate::model::Model;
use crate::rules::{Finding, Rule, Scene, Subject};

/// A function at warning level when it reaches the warning limit of either measure, at info level when it reaches the
/// info limit of either. It names its function node unless another function of the file has its name and lines.
pub struct Complexity;

impl Complexity {
    fn run_reaches(function: &Function, limits: Limits) -> bool {
        function.complexity >= limits.complexity || function.nesting >= limits.nesting
    }

    /// The level a function is at, if any.
    fn run_level(function: &Function) -> Option<Severity> {
        [(WARNING, Severity::Warning), (INFO, Severity::Info)]
            .into_iter()
            .find_map(|(limits, level)| Self::run_reaches(function, limits).then_some(level))
    }
}

impl Rule for Complexity {
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding> {
        let model = scene.model;
        let functions = model.functions();
        let declared = functions.iter().fold(
            HashMap::new(),
            |mut seen: HashMap<(usize, &str, u32, u32), usize>, &(file, function)| {
                *seen
                    .entry((file, &function.name, function.line, function.end))
                    .or_default() += 1;
                seen
            },
        );
        functions
            .iter()
            .enumerate()
            .filter_map(|(at, &(file, function))| {
                let severity = Self::run_level(function)?;
                let path = model.files()[file].0.path.clone();
                let unique = declared[&(file, function.name.as_str(), function.line, function.end)] == 1;
                Some(Finding {
                    code: Code::Complexity,
                    props: None,
                    severity,
                    title: format!(
                        "{}{}",
                        function.name,
                        [TITLE_CALL, ""][usize::from(function.name.ends_with(')'))]
                    ),
                    nodes: unique.then(|| Model::function_id(at)).into_iter().collect(),
                    subject: Subject::Function {
                        file: path,
                        name: function.name.clone(),
                        line: function.line,
                        end: function.end,
                    },
                    edges: Vec::new(),
                })
            })
            .collect()
    }
}
