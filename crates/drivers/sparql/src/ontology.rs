//! An RDF ontology as a `graph/0.1` document and its `view/0.1`: the quickest honest path from OWL/RDFS to the core.
//!
//! This is a converter for a quick test, not a domain: it keeps what the core can draw and counts what it drops.
//!
//! - A class (an IRI typed `owl:Class`, or the target of a `rdfs:subClassOf`) is a node of label `Class`; its id is
//!   its IRI, its name its `rdfs:label` or the IRI's last segment. Classes marked `owl:deprecated true` are skipped.
//! - `rdfs:subClassOf` is containment. With several named superclasses the first one in the file is the `parent`;
//!   the others become `subclass` edges from the class to that superclass, so no inheritance is lost.
//! - `C rdfs:subClassOf [owl:onProperty P; owl:someValuesFrom D]` is an edge `C -> D` labelled by `P`'s `rdfs:label`
//!   (or its last segment): `part of`, `regulates`. Any other class expression is counted and dropped.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use kernel::model::graph::{Edge, Graph};
use oxigraph::io::{RdfFormat, RdfParser};
use oxigraph::model::vocab::{rdf, rdfs};
use oxigraph::model::{NamedOrBlankNode, Term};
use serde_json::{Value, json};

use crate::bank::{
    CLASS_LABEL, OWL_CLASS, OWL_DEPRECATED, OWL_EXTENSION, OWL_ON_PROPERTY, OWL_SOME_VALUES_FROM, SUBCLASS_LABEL,
};
use crate::build;
use crate::error::{Error, Result};

/// The converted ontology and what the conversion did.
#[derive(Debug)]
pub struct Converted {
    pub graph: Graph,
    pub view: Value,
    pub triples: usize,
    pub deprecated: usize,
    /// Classes with more than one named superclass.
    pub multiple: usize,
    /// `owl:someValuesFrom` restrictions kept as typed edges.
    pub restrictions: usize,
    /// Superclass expressions the core cannot draw (intersections, unions, anonymous fillers).
    pub dropped: usize,
}

enum Target {
    Named(String),
    Blank(String),
}

#[derive(Default)]
struct Collected {
    declared: Vec<String>,
    seen: HashSet<String>,
    labels: HashMap<String, String>,
    deprecated: HashSet<String>,
    supers: Vec<(String, Target)>,
    onto: HashMap<String, String>,
    filler: HashMap<String, String>,
    triples: usize,
}

impl Collected {
    fn read(&mut self, subject: NamedOrBlankNode, predicate: &str, object: Term) {
        self.triples += 1;
        match (subject, object) {
            (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) if predicate == rdf::TYPE.as_str() => {
                (o.as_str() == OWL_CLASS && self.seen.insert(s.as_str().to_owned()))
                    .then(|| self.declared.push(s.as_str().to_owned()));
            }
            (NamedOrBlankNode::NamedNode(s), Term::Literal(l)) if predicate == rdfs::LABEL.as_str() => {
                self.labels
                    .entry(s.as_str().to_owned())
                    .or_insert_with(|| l.value().to_owned());
            }
            (NamedOrBlankNode::NamedNode(s), Term::Literal(l)) if predicate == OWL_DEPRECATED => {
                (l.value() == "true").then(|| self.deprecated.insert(s.as_str().to_owned()));
            }
            (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) if predicate == rdfs::SUB_CLASS_OF.as_str() => {
                self.supers
                    .push((s.as_str().to_owned(), Target::Named(o.as_str().to_owned())));
            }
            (NamedOrBlankNode::NamedNode(s), Term::BlankNode(o)) if predicate == rdfs::SUB_CLASS_OF.as_str() => {
                self.supers
                    .push((s.as_str().to_owned(), Target::Blank(o.as_str().to_owned())));
            }
            (NamedOrBlankNode::BlankNode(b), Term::NamedNode(o)) if predicate == OWL_ON_PROPERTY => {
                self.onto.insert(b.as_str().to_owned(), o.as_str().to_owned());
            }
            (NamedOrBlankNode::BlankNode(b), Term::NamedNode(o)) if predicate == OWL_SOME_VALUES_FROM => {
                self.filler.insert(b.as_str().to_owned(), o.as_str().to_owned());
            }
            _ => {}
        }
    }

    fn name(&self, iri: &str) -> String {
        self.labels
            .get(iri)
            .cloned()
            .unwrap_or_else(|| iri.rsplit(['/', '#']).next().unwrap_or(iri).to_owned())
    }
}

fn edge(from: &str, to: &str, label: String) -> Edge {
    Edge {
        from: from.to_owned(),
        to: to.to_owned(),
        label,
        weight: 1.0,
        props: None,
    }
}

/// The RDF syntax a file's extension names; `owl` is RDF/XML by convention, which the library does not list.
///
/// # Errors
/// The extension names no RDF syntax.
pub fn format(path: &Path) -> Result<RdfFormat> {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(|e| {
            if e == OWL_EXTENSION {
                Some(RdfFormat::RdfXml)
            } else {
                RdfFormat::from_extension(e)
            }
        })
        .ok_or_else(|| Error::Rdf(format!("{}: no RDF syntax for this extension", path.display())))
}

/// Convert the RDF in `reader`.
///
/// # Errors
/// The RDF does not parse.
pub fn convert(reader: impl Read, format: RdfFormat) -> Result<Converted> {
    let mut found = Collected::default();
    for quad in RdfParser::from_format(format).for_reader(reader) {
        let quad = quad.map_err(|e| Error::Rdf(e.to_string()))?;
        found.read(quad.subject, quad.predicate.as_str(), quad.object);
    }
    let live = |iri: &str| !found.deprecated.contains(iri);
    let mut ids: Vec<String> = found.declared.iter().filter(|c| live(c)).cloned().collect();
    let mut known: HashSet<String> = ids.iter().cloned().collect();
    let targets = found.supers.iter().filter_map(|(_, t)| match t {
        Target::Named(iri) if live(iri) => Some(iri),
        _ => None,
    });
    for iri in targets {
        known.insert(iri.clone()).then(|| ids.push(iri.clone()));
    }
    let mut parents: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut edges = Vec::new();
    let (mut restrictions, mut dropped) = (0, 0);
    for (sub, target) in found.supers.iter().filter(|(sub, _)| known.contains(sub)) {
        match target {
            Target::Named(iri) if known.contains(iri) && iri != sub => parents.entry(sub).or_default().push(iri),
            Target::Named(_) => {}
            Target::Blank(b) => match (found.onto.get(b), found.filler.get(b)) {
                (Some(property), Some(filler)) if known.contains(filler) => {
                    restrictions += 1;
                    edges.push(edge(sub, filler, found.name(property)));
                }
                _ => dropped += 1,
            },
        }
    }
    let multiple = parents.values().filter(|p| p.len() > 1).count();
    let nodes = ids
        .iter()
        .map(|id| {
            build::node(
                id,
                CLASS_LABEL,
                &found.name(id),
                parents
                    .get(id.as_str())
                    .and_then(|p| p.first())
                    .map(|p| (*p).to_owned()),
            )
        })
        .collect();
    let subclass = ids.iter().flat_map(|id| {
        parents
            .get(id.as_str())
            .into_iter()
            .flat_map(|p| p.iter().skip(1))
            .map(|p| edge(id, p, SUBCLASS_LABEL.to_owned()))
    });
    let edges = subclass.chain(edges).collect();
    Ok(Converted {
        graph: build::graph(Some("ontology".to_owned()), None, nodes, edges),
        view: json!({
            "schema": "view/0.1",
            "roles": { CLASS_LABEL: "container" },
            "strategy": { "type": "containment" },
            "theme": { "name": "blossom" }
        }),
        triples: found.triples,
        deprecated: found.deprecated.len(),
        multiple,
        restrictions,
        dropped,
    })
}

#[cfg(test)]
mod tests;
