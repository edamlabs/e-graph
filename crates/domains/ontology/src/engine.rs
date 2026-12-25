//! The ontology engine: the domain's side of the generic mechanism.

use engine::{Domain, Emit, Harvest, Reading, Source, Want};

#[cfg(feature = "reason")]
use std::collections::BTreeMap;
#[cfg(feature = "reason")]
use std::path::PathBuf;

#[cfg(feature = "reason")]
use crate::adapters::cache::{CacheAdapter, Found};
#[cfg(feature = "reason")]
use crate::adapters::dl::DlAdapter;
use crate::adapters::{RdfAdapter, ShaclAdapter};
use crate::bank;
use crate::facts::Facts;
use crate::model::{Entry, Ontologies};
use crate::rules;
use crate::view;
#[cfg(feature = "reason")]
use rayon::prelude::*;

/// The ontology domain: how its classes are read, and — built with `reason` — whether each file is classified by the
/// OWL 2 DL reasoner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ontology {
    reading: view::Reading,
    #[cfg(feature = "reason")]
    reason: bool,
    #[cfg(feature = "reason")]
    cache: Option<PathBuf>,
}

impl Ontology {
    /// The same domain, drawing its classes by `reading`.
    #[must_use]
    pub fn with_reading(mut self, reading: view::Reading) -> Self {
        self.reading = reading;
        self
    }

    /// The same domain, classifying each file by the OWL 2 DL reasoner when `reason` holds: opt-in, it is the cost.
    #[cfg(feature = "reason")]
    #[must_use]
    pub fn with_reason(self, reason: bool) -> Self {
        Self { reason, ..self }
    }

    /// The same domain, keeping what the reasoner finds per closure of files in the file at `cache`: a closure whose
    /// files did not change is not classified again. The graph is the same with or without it.
    #[cfg(feature = "reason")]
    #[must_use]
    pub fn with_cache(self, cache: Option<PathBuf>) -> Self {
        Self { cache, ..self }
    }

    /// Whether a scan parses the file at `path`: by its extension, never its syntax.
    #[must_use]
    pub fn takes(path: &str) -> bool {
        path.rsplit_once('.')
            .is_some_and(|(_, ext)| bank::EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
    }
}

#[cfg(feature = "reason")]
impl Ontology {
    /// Each file classified with what it imports inside the tree, in parallel, unless the cache holds its closure; the
    /// kept bytes dropped after, the cache rewritten with this tree's closures.
    fn emit_reason(&self, mut ontologies: Ontologies) -> Ontologies {
        let cache = CacheAdapter::open(self.cache.as_deref());
        let closures = ontologies.closures();
        let keys: Vec<String> = (closures.iter())
            .map(|closure| CacheAdapter::key(closure.iter().map(|&i| ontologies.files[i].hash.as_str())))
            .collect();
        let found: Vec<Option<Found>> = (closures.par_iter().zip(keys.par_iter()))
            .map(|(closure, key)| {
                cache.get(key).cloned().or_else(|| {
                    let files: Option<Vec<(&str, &[u8])>> = (closure.iter())
                        .map(|&i| &ontologies.files[i])
                        .map(|entry| entry.facts.source.as_deref().map(|bytes| (entry.path.as_str(), bytes)))
                        .collect();
                    files.map(|files| DlAdapter.unsatisfiable(&files))
                })
            })
            .collect();
        let kept: BTreeMap<String, Found> = (keys.iter().zip(&found))
            .filter_map(|(key, outcome)| Some((key.clone(), outcome.clone()?)))
            .collect();
        cache.keep(&kept);
        ontologies.files.iter_mut().zip(found).for_each(|(entry, found)| {
            entry.facts.source = None;
            match found {
                Some(Ok(unsatisfiable)) => entry.facts.unsatisfiable = unsatisfiable,
                Some(Err(why)) => entry.facts.unreasoned = Some(why),
                None => {}
            }
        });
        ontologies
    }
}

impl Domain for Ontology {
    type Facts = Facts;

    fn enters(&self, dir: &str) -> bool {
        !dir.rsplit('/').next().is_some_and(|name| name.starts_with('.'))
    }

    fn wants(&self, path: &str) -> Want {
        if Self::takes(path) { Want::Parse } else { Want::Skip }
    }

    fn reads(&self) -> Reading {
        Reading::Bytes
    }

    #[cfg(not(feature = "reason"))]
    fn parse(&self, _source: &Source, bytes: &[u8]) -> Facts {
        RdfAdapter.read(bytes)
    }

    #[cfg(feature = "reason")]
    fn parse(&self, _source: &Source, bytes: &[u8]) -> Facts {
        let facts = RdfAdapter.read(bytes);
        Facts {
            source: self.reason.then(|| bytes.to_vec()),
            ..facts
        }
    }

    fn emit(&self, harvest: Harvest<Facts>) -> Emit {
        let ontologies = Ontologies {
            title: harvest.title,
            files: harvest
                .parsed
                .into_iter()
                .map(|(source, facts)| Entry {
                    path: source.path,
                    hash: source.hash,
                    facts,
                })
                .collect(),
            cap: bank::INDIVIDUALS,
        };
        #[cfg(feature = "reason")]
        let ontologies = self.emit_reason(ontologies);
        let mut graph = ontologies.graph();
        let shacl = ontologies
            .shacl()
            .map(|statements| ShaclAdapter.violations(&statements));
        let found = rules::shacl(&ontologies, shacl.as_ref(), &graph);
        graph.signals = rules::run(&ontologies).into_iter().chain(found).collect();
        Emit {
            graph,
            view: view::of(self.reading),
        }
    }
}

#[cfg(test)]
mod tests;
