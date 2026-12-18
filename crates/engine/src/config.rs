//! `annotators.toml`: the annotators a run plugs in, each a command that speaks the stdio protocol.
//!
//! ```toml
//! [[annotator]]
//! command = ["python3", "probe.py"]
//! mode = "job"        # optional: overrides the manifest's
//! timeout_ms = 5000   # optional: silence allowed before the process is killed
//!
//! [tuning]            # optional: every key too, each defaulting to what the engine always did
//! batch = 256         # most nodes in one message
//! workers = 0         # threads for the annotators; 0 is one per core
//! inline_limit = 5000 # most nodes a door runs inline
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use egraph_core::model::annotation::{AnnotationError, ErrorKind};
use serde::Deserialize;

use crate::annotator::{Annotator, Registry};
use crate::stdio::{Spec, StdioAnnotator};
use crate::tuning::Tuning;

/// A config that cannot be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("io: {0}: {1}")]
    Io(String, std::io::Error),
    #[error("annotators.toml: {0}")]
    Parse(#[from] toml::de::Error),
}

/// The annotators of a file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default, rename = "annotator")]
    pub annotators: Vec<Spec>,
    #[serde(default)]
    pub tuning: Tuning,
}

/// A registry started from a config, and how each of its annotators was started (a job needs it again).
pub struct Loaded {
    pub registry: Registry,
    /// By namespace.
    pub specs: BTreeMap<String, Spec>,
    pub tuning: Tuning,
}

impl Config {
    /// The config in `text`.
    ///
    /// # Errors
    /// Text that is not an `annotators.toml`.
    pub fn parse(text: &str) -> Result<Self, Error> {
        Ok(toml::from_str(text)?)
    }

    /// The config in the file at `path`.
    ///
    /// # Errors
    /// A file that cannot be read, or is not an `annotators.toml`.
    pub fn load(path: &Path) -> Result<Self, Error> {
        Self::parse(&fs::read_to_string(path).map_err(|e| Error::Io(path.display().to_string(), e))?)
    }

    /// Start every annotator. One that cannot start, or is refused, is a record in the registry, not a failure.
    #[must_use]
    pub fn registry(&self) -> Loaded {
        let mut loaded = Loaded {
            registry: Registry::new(),
            specs: BTreeMap::new(),
            tuning: self.tuning,
        };
        for spec in &self.annotators {
            let namespace = spec.command.join(" ");
            match StdioAnnotator::spawn(spec) {
                Err(failure) => loaded.registry.refuse(failure.record(&namespace)),
                Ok(annotator) => {
                    let name = annotator.manifest().namespace.name.clone();
                    match loaded.registry.add_within(Arc::new(annotator), spec.timeout()) {
                        Ok(()) => {
                            loaded.specs.insert(name, spec.clone());
                        }
                        Err(refusal) => loaded.registry.refuse(AnnotationError {
                            kind: ErrorKind::Refused,
                            ..refusal.record()
                        }),
                    }
                }
            }
        }
        loaded
    }
}
