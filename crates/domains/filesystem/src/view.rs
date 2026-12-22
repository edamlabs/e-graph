//! The view the filesystem domain ships: directories contain directories and files, ordered by containment, files
//! drawn by their bytes.

use kernel::model::view::{self, Metrics, Role, Strategy, View};
use serde_json::json;

use crate::bank;

/// The filesystem view.
#[must_use]
pub fn of() -> View {
    View {
        schema: view::SCHEMA.to_owned(),
        roles: [(bank::DIRECTORY, Role::Container), (bank::FILE, Role::Unit)]
            .into_iter()
            .map(|(label, role)| (label.to_owned(), role))
            .collect(),
        strategy: Strategy::Containment,
        metrics: Metrics {
            unit_size: Some(bank::BYTES.to_owned()),
            element_size: None,
            element_order: None,
        },
        limits: None,
        annotations: None,
        theme: Some(json!({ "name": bank::THEME })),
    }
}
