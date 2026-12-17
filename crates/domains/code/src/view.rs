//! The view the code domain ships: which label plays which role, what orders, what sizes.

use egraph_core::model::view::{self, Limits, Metrics, Role, Strategy, View};
use serde_json::json;

use crate::bank;

/// The code view: modules contain directories contain files contain functions, ordered by imports, drawn `depth`
/// container levels deep.
#[must_use]
pub fn of(depth: u32) -> View {
    View {
        schema: view::SCHEMA.to_owned(),
        roles: [
            (bank::MODULE, Role::Container),
            (bank::DIRECTORY, Role::Container),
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
        limits: Some(Limits {
            max_depth: Some(depth),
            ..Limits::default()
        }),
        annotations: None,
        theme: Some(json!({ "name": "blossom" })),
    }
}
