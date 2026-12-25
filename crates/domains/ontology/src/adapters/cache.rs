//! The reasoner's cache, built only with the `reason` feature: what it found for each closure of files, kept on disk between scans: a closure whose files are unchanged
//! is not classified again. The key is the hash of the closure's file hashes, the file first; the cache is stamped by
//! the domain's and the reasoner's versions, and a stamp that differs, or a file that does not read, is an empty cache.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::bank;

/// One closure's outcome: the classes proved empty, or why it could not be classified.
pub type Found = Result<Vec<String>, String>;

/// The cache file and what it held when the scan began.
#[derive(Debug, Default)]
pub struct CacheAdapter {
    path: Option<PathBuf>,
    held: BTreeMap<String, Found>,
}

impl CacheAdapter {
    fn stamp() -> String {
        format!("{}@{} {}", bank::NAME, env!("CARGO_PKG_VERSION"), bank::REASONER)
    }

    fn read_found(value: &Value) -> Option<Found> {
        match (value.get(bank::CACHE_UNSATISFIABLE), value.get(bank::CACHE_UNREASONED)) {
            (Some(Value::Array(classes)), None) => classes
                .iter()
                .map(|c| c.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .map(Ok),
            (None, Some(Value::String(why))) => Some(Err(why.clone())),
            _ => None,
        }
    }

    fn read(path: &Path) -> BTreeMap<String, Found> {
        let document: Option<Value> = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        document
            .filter(|d| d.get(bank::CACHE_STAMP).and_then(Value::as_str) == Some(Self::stamp().as_str()))
            .and_then(|d| d.get(bank::CACHE_CLOSURES).and_then(Value::as_object).cloned())
            .map_or_else(BTreeMap::new, |closures| {
                (closures.iter())
                    .filter_map(|(key, value)| Some((key.clone(), Self::read_found(value)?)))
                    .collect()
            })
    }

    /// The cache at `path`, read now; none when `path` is none.
    #[must_use]
    pub fn open(path: Option<&Path>) -> Self {
        Self {
            path: path.map(Path::to_path_buf),
            held: path.map_or_else(BTreeMap::new, Self::read),
        }
    }

    /// The key of a closure: the hash of its files' hashes, in closure order.
    #[must_use]
    pub fn key<'a>(hashes: impl Iterator<Item = &'a str>) -> String {
        kernel::hash::sha256(hashes.collect::<Vec<_>>().join("\n").as_bytes())
    }

    /// What an earlier scan found for the closure keyed `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Found> {
        self.held.get(key)
    }

    /// Write the outcomes of this scan's closures, and only those: a closure gone from the tree leaves the cache. Its
    /// directory is made when missing (a scan writes the cache before its documents); a write that fails costs the
    /// next scan its reuse, never this scan its result.
    pub fn keep(&self, found: &BTreeMap<String, Found>) {
        let Some(path) = &self.path else { return };
        let closures: serde_json::Map<String, Value> = (found.iter())
            .map(|(key, outcome)| {
                let value = match outcome {
                    Ok(classes) => json!({ bank::CACHE_UNSATISFIABLE: classes }),
                    Err(why) => json!({ bank::CACHE_UNREASONED: why }),
                };
                (key.clone(), value)
            })
            .collect();
        let document = json!({ bank::CACHE_STAMP: Self::stamp(), bank::CACHE_CLOSURES: closures });
        let _ = path.parent().map_or(Ok(()), fs::create_dir_all);
        let _ = serde_json::to_vec(&document).map(|bytes| fs::write(path, bytes));
    }
}

#[cfg(test)]
mod tests;
