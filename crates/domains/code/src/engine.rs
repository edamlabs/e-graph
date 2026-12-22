//! The code engine: the domain's side of the generic mechanism.

use engine::{Domain, Emit, Harvest, Source, Want};
use kernel::model::graph::Graph;

use crate::adapters::{self, Language};
use crate::bank;
use crate::facts::Facts;
use crate::model::{Model, Select};
use crate::rules;
use crate::rules::config::Settings;
use crate::view;

/// The code domain, over the languages it was given.
pub struct Code {
    select: Select,
    depth: u32,
    settings: Settings,
    languages: Vec<&'static dyn Language>,
}

impl Code {
    /// The domain reading only the languages whose extensions are named; all of them when none is.
    #[must_use]
    pub fn of(extensions: &[String]) -> Self {
        let named = |language: &&'static dyn Language| {
            extensions.is_empty() || language.extensions().iter().any(|e| extensions.iter().any(|x| x == e))
        };
        Self {
            select: Select::of(),
            depth: bank::FOLD,
            settings: Settings::default(),
            languages: adapters::LANGUAGES.iter().copied().filter(named).collect(),
        }
    }

    /// The same domain whose view draws `depth` container levels (at least one) before anything is unfolded.
    #[must_use]
    pub fn with_depth(self, depth: u32) -> Self {
        Self {
            depth: depth.max(1),
            ..self
        }
    }

    /// The same domain whose opt-in rules run as `settings` configure them.
    #[must_use]
    pub fn with_settings(self, settings: Settings) -> Self {
        Self { settings, ..self }
    }

    fn parse_language(&self, path: &str) -> Option<&'static dyn Language> {
        let extension = path.rsplit_once('.').map(|(_, e)| e)?;
        self.languages
            .iter()
            .copied()
            .find(|language| language.extensions().contains(&extension))
    }
}

impl Domain for Code {
    type Facts = Facts;

    fn enters(&self, dir: &str) -> bool {
        !self.select.excluded(&format!("{dir}/"))
    }

    fn wants(&self, path: &str) -> Want {
        let marker = path.rsplit('/').next().is_some_and(|name| {
            bank::MARKERS.contains(&name)
                || self
                    .languages
                    .iter()
                    .any(|language| language.manifests().contains(&name))
        });
        match (self.select.excluded(path), self.parse_language(path).is_some(), marker) {
            (true, _, _) | (false, false, false) => Want::Skip,
            (false, true, _) => Want::Parse,
            (false, false, true) => Want::Note,
        }
    }

    fn parse(&self, source: &Source, _bytes: &[u8]) -> Facts {
        self.parse_language(&source.path)
            .map_or_else(Facts::default, |language| language.parse(source))
    }

    fn emit(&self, harvest: Harvest<Facts>) -> Emit {
        let model = Model::of(&harvest, &self.select);
        Emit {
            graph: Graph {
                signals: rules::of(&model, &self.settings),
                ..model.graph(&harvest.title)
            },
            view: view::of(self.depth),
        }
    }
}
