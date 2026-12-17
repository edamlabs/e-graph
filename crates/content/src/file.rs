//! The files of a directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::port::Port;

/// Reads the files under one directory: what a path names must lie inside it, symlinks followed, or it is not read.
#[derive(Debug, Clone)]
pub struct FilePort {
    root: PathBuf,
}

impl FilePort {
    /// A port over `root`.
    ///
    /// # Errors
    /// A root that cannot be resolved to a directory.
    pub fn rooted(root: impl AsRef<Path>) -> io::Result<Self> {
        Ok(Self {
            root: root.as_ref().canonicalize()?,
        })
    }
}

impl Port for FilePort {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let at = self.root.join(path).canonicalize().ok()?;
        at.starts_with(&self.root).then(|| fs::read(at).ok()).flatten()
    }
}
