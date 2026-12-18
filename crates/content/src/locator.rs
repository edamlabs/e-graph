//! The locator a node carries in `source`: which file, which bytes of it, and the digest the file had when read.

use serde::Deserialize;
use serde_json::Value;

use crate::bank;

/// Where the text a node stands for lies. No range is the whole file; no hash is the digest of the file's own node.
#[derive(Debug, Deserialize)]
pub struct Locator {
    pub uri: String,
    #[serde(default)]
    range: Range,
    pub hash: Option<String>,
}

/// The bytes of a file a node spans, half-open; the line beside them is for people.
#[derive(Debug, Default, Deserialize)]
struct Range {
    start: Option<usize>,
    end: Option<usize>,
}

impl Locator {
    /// The locator of a whole file, checked against `hash` when one is given.
    #[must_use]
    pub fn whole(uri: &str, hash: Option<String>) -> Self {
        Self {
            uri: uri.to_owned(),
            range: Range::default(),
            hash,
        }
    }

    /// The locator a node's `source` holds, or `None` when it names no file.
    #[must_use]
    pub fn of(source: &Value) -> Option<Self> {
        Self::deserialize(source).ok()
    }

    /// The uri and digest a whole-file locator names: what the nodes of that file are checked against.
    #[must_use]
    pub fn digest_of(source: &Value) -> Option<(&str, &str)> {
        let source = source.as_object().filter(|source| !source.contains_key(bank::RANGE))?;
        Some((source.get(bank::URI)?.as_str()?, source.get(bank::HASH)?.as_str()?))
    }

    /// The bytes it spans, or `None` for the whole file.
    #[must_use]
    pub fn span(&self) -> Option<std::ops::Range<usize>> {
        self.range.start.zip(self.range.end).map(|(start, end)| start..end)
    }
}
