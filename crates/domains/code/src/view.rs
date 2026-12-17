//! The view the code domain ships: which label plays which role, what orders, what sizes.

use egraph_core::model::view::{self, Metrics, Role, Strategy, View};
use serde_json::json;

use crate::bank;

/// The code view: modules contain files contain functions, ordered by imports.
#[must_use]
pub fn of() -> View {
    View {
        schema: view::SCHEMA.to_owned(),
        roles: [
            (bank::MODULE, Role::Container),
            (bank::FILE, Role::Unit),
            (bank::FUNCTION, Role::Element),
        ]
        .into_iter()
        .map(|(label, role)| (label.to_owned(), role))
        .collect(),
        strategy: Strategy::DependencyLayers {
            relations: vec![bank::IMPORTS.to_owned()],
            emit_cycle_signals: false,
            tiebreak: Some(bank::LABEL.to_owned()),
        },
        metrics: Metrics {
            unit_size: Some(bank::LOC.to_owned()),
            element_size: Some(bank::COMPLEXITY.to_owned()),
            element_order: Some(bank::ORDER.to_owned()),
        },
        limits: None,
        theme: Some(json!({ "name": "blossom" })),
    }
}
