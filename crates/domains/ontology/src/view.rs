//! The views the ontology domain ships over one graph: the hierarchy folded by containment, or ordered by
//! `subclass` into dependency layers, restrictions and extra types drawn as threads.

use std::str::FromStr;

use kernel::model::view::{self, Metrics, Role, Strategy, View};
use serde_json::json;

use crate::bank;

/// How the classes are read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reading {
    /// Each class inside its primary superclass.
    #[default]
    Containment,
    /// Each class above every superclass it names.
    Layers,
}

impl Reading {
    /// The word a door names this reading by.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Containment => bank::CONTAINMENT,
            Self::Layers => bank::LAYERS,
        }
    }
}

impl FromStr for Reading {
    type Err = String;

    /// The reading named by `word`, as [`Reading::word`] writes it.
    fn from_str(word: &str) -> Result<Self, String> {
        [Self::Containment, Self::Layers]
            .into_iter()
            .find(|reading| reading.word() == word)
            .ok_or_else(|| format!("unknown reading `{word}`: one of containment, layers"))
    }
}

/// The ontology view under `reading`.
#[must_use]
pub fn of(reading: Reading) -> View {
    View {
        schema: view::SCHEMA.to_owned(),
        roles: [
            (bank::TREE, Role::Container),
            (bank::ONTOLOGY, Role::Container),
            (bank::CLASS, Role::Container),
            (bank::TERM, Role::Unit),
            (bank::PROPERTIES, Role::Unit),
            (bank::PROPERTY, Role::Element),
            (bank::INDIVIDUAL, Role::Element),
        ]
        .into_iter()
        .map(|(label, role)| (label.to_owned(), role))
        .collect(),
        strategy: match reading {
            Reading::Containment => Strategy::Containment,
            Reading::Layers => Strategy::DependencyLayers {
                relations: vec![bank::SUBCLASS.to_owned()],
                emit_cycle_signals: true,
                tiebreak: None,
            },
        },
        metrics: Metrics {
            unit_size: None,
            element_size: None,
            element_order: None,
        },
        limits: None,
        annotations: None,
        theme: Some(json!({ "name": bank::THEME })),
    }
}
