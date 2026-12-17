//! What a node answers: its text, or why it has none.

use serde::{Deserialize, Serialize};

/// Why a node has no text: its file changed since the graph was read, or cannot be read at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Stale,
    Missing,
}

/// The text of a node and the bytes of its file it came from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Text {
    pub uri: String,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// A node that has no text, and why.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Refusal {
    pub uri: String,
    pub state: State,
}

/// What one node answers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Content {
    Text(Text),
    Refused(Refusal),
}

impl Content {
    /// A node with no text because of `state`.
    #[must_use]
    pub fn refused(uri: &str, state: State) -> Self {
        Self::Refused(Refusal {
            uri: uri.to_owned(),
            state,
        })
    }
}
