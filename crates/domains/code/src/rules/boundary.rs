//! `architecture/boundary`: imports from one configured layer to another that a layer rule forbids. Opt-in: without
//! `boundaries` in the configuration it does not run. Every resolved file import is checked, type-only included —
//! it still depends on the other layer's code; files in no layer and files of one layer are not checked.

use std::collections::{BTreeMap, BTreeSet};

use egraph_core::model::graph::Severity;

use crate::bank::rules::{Code, TITLE_BOUNDARY};
use crate::model::Model;
use crate::rules::config::Boundaries;
use crate::rules::{Finding, Subject};

/// One finding per pair of layers whose imports a rule forbids, with the file imports that cross it.
pub struct Boundary<'c>(pub &'c Boundaries);

impl Boundary<'_> {
    /// Its findings over a model.
    #[must_use]
    pub fn run(&self, model: &Model<'_>) -> Vec<Finding> {
        let files = model.files();
        let layers = files
            .iter()
            .map(|(source, _)| self.0.layer_of(&source.path))
            .collect::<Vec<_>>();
        let mut crossed: BTreeMap<(&str, &str), BTreeSet<(usize, usize)>> = BTreeMap::new();
        model
            .ties()
            .keys()
            .filter_map(|&(from, to)| {
                let pair = (layers[from]?, layers[to]?);
                (pair.0 != pair.1 && self.0.forbidding(pair.0, pair.1).is_some()).then_some((pair, (from, to)))
            })
            .for_each(|(pair, files)| {
                crossed.entry(pair).or_default().insert(files);
            });
        crossed
            .into_iter()
            .map(|((from, to), imports)| {
                let path = |at: usize| files[at].0.path.as_str();
                let nodes = imports
                    .iter()
                    .map(|&(at, _)| path(at))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .map(Model::file_id)
                    .collect();
                Finding {
                    code: Code::Boundary,
                    props: None,
                    severity: Severity::Warning,
                    title: format!("{from}{TITLE_BOUNDARY}{to}"),
                    nodes,
                    edges: imports
                        .iter()
                        .map(|&(a, b)| [Model::file_id(path(a)), Model::file_id(path(b))])
                        .collect(),
                    subject: Subject::Boundary {
                        from: from.to_owned(),
                        to: to.to_owned(),
                    },
                }
            })
            .collect()
    }
}
