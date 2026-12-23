//! The ontology engine: the domain's side of the generic mechanism.

use engine::{Domain, Emit, Harvest, Reading, Source, Want};

use crate::adapters::RdfAdapter;
use crate::bank;
use crate::facts::Facts;
use crate::model::{Entry, Ontologies};
use crate::rules;
use crate::view;

/// The ontology domain: how its classes are read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ontology {
    reading: view::Reading,
}

impl Ontology {
    /// The same domain, drawing its classes by `reading`.
    #[must_use]
    pub fn with_reading(self, reading: view::Reading) -> Self {
        Self { reading }
    }

    /// Whether a scan parses the file at `path`: by its extension, never its syntax.
    #[must_use]
    pub fn takes(path: &str) -> bool {
        path.rsplit_once('.')
            .is_some_and(|(_, ext)| bank::EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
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

    fn parse(&self, _source: &Source, bytes: &[u8]) -> Facts {
        RdfAdapter.read(bytes)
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
        let mut graph = ontologies.graph();
        graph.signals = rules::run(&ontologies);
        Emit {
            graph,
            view: view::of(self.reading),
        }
    }
}

#[cfg(test)]
mod tests;
