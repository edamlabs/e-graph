//! Browser door of the core: JSON text in, JSON text out, failures as `code: message`.

use kernel::error::DoorCode;
use kernel::model::graph::Graph;
use kernel::model::view::{Cut, View};
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

/// Document parsed, a failure worded `parse: <name>: <detail>`.
fn parse<T: DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("{}: {name}: {e}", DoorCode::Parse))
}

fn core(e: &kernel::error::Error) -> String {
    format!("{}: {}", e.code, e.message)
}

/// Check a graph against its view.
///
/// # Errors
/// A `code: message` string when a document does not parse or the graph breaks the view.
pub fn validate_text(graph: &str, view: &str) -> Result<(), String> {
    kernel::validate(&parse::<Graph>("graph", graph)?, &parse::<View>("view", view)?).map_err(|e| core(&e))
}

/// Projection as the CLI writes it: pretty JSON and a trailing newline.
///
/// # Errors
/// A `code: message` string when a document does not parse or the graph breaks the view.
pub fn project_text(graph: &str, view: &str, cut: &str) -> Result<String, String> {
    let projection = kernel::project(
        &parse::<Graph>("graph", graph)?,
        &parse::<View>("view", view)?,
        &parse::<Cut>("cut", cut)?,
    )
    .map_err(|e| core(&e))?;
    let text = serde_json::to_string_pretty(&projection).map_err(|e| format!("{}: {e}", DoorCode::Serialize))?;
    Ok(format!("{text}\n"))
}

/// Check a graph against its view.
///
/// # Errors
/// A `code: message` string.
#[wasm_bindgen]
pub fn validate(graph: &str, view: &str) -> Result<(), JsValue> {
    validate_text(graph, view).map_err(|e| JsValue::from_str(&e))
}

/// Project a graph through its view and cut; the bytes the CLI writes.
///
/// # Errors
/// A `code: message` string.
#[wasm_bindgen]
pub fn project(graph: &str, view: &str, cut: &str) -> Result<String, JsValue> {
    project_text(graph, view, cut).map_err(|e| JsValue::from_str(&e))
}

#[cfg(test)]
mod tests;
