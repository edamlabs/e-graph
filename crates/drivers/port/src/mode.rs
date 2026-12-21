//! How a driver writes a graph into a store.

use std::fmt;
use std::str::FromStr;

/// How a driver writes a graph into a store.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Real labels and types, named by [`crate::names::Names`], with the document's own labels kept as properties.
    #[default]
    Typed,
    /// One label and one type for all, the document's labels as properties: what the bench measures.
    Flat,
}

impl Mode {
    /// The word on a command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Typed => "typed",
            Self::Flat => "flat",
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "typed" => Ok(Self::Typed),
            "flat" => Ok(Self::Flat),
            other => Err(format!("`{other}` is not a mode: typed or flat")),
        }
    }
}
