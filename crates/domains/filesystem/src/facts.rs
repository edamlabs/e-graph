//! What reading one file yields.

/// How a text file's tokens are counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Count {
    /// Bytes over a measured ratio, rounded up: free, and declared an estimate.
    #[default]
    Estimate,
    /// Exactly, by the `o200k_base` encoding.
    O200k,
}

impl Count {
    /// The word the root's props name this count by.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Estimate => "estimate",
            Self::O200k => "o200k",
        }
    }
}

/// The facts of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// Its size in bytes.
    pub bytes: u64,
    /// Its format by content (a media type), when the bytes say it.
    pub format: Option<String>,
    pub content: Content,
}

/// Whether the file reads as text, and what text yields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text {
        lines: u64,
        tokens: u64,
        language: Option<String>,
    },
    Binary,
}
