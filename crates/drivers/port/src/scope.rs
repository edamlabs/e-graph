//! What an ingest owns in a store it shares.

use std::fmt;
use std::str::FromStr;

use crate::names::NamingError;

/// What an ingest owns in a store it shares: a typed ingest replaces what its own scope wrote and nothing else.
///
/// A word of ASCII letters, digits, `_` and `-` (not starting with `-`): it is a property value, an IRI segment and a
/// key part with no escaping, and it holds no `:` so that `scope:id` is injective.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Scope(String);

impl Scope {
    /// The scope as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Scope {
    type Err = NamingError;

    fn from_str(text: &str) -> Result<Self, NamingError> {
        let word = !text.starts_with('-')
            && !text.is_empty()
            && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        word.then(|| Self(text.to_owned()))
            .ok_or_else(|| NamingError::Scope(text.to_owned()))
    }
}
