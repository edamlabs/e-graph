//! Where bytes come from: one port per uri scheme.

/// A place bytes are read from. A domain whose content is not a file's bytes registers its own.
pub trait Port: Send + Sync {
    /// The bytes behind `path` (the uri without its scheme), or `None` when they cannot be read.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}
