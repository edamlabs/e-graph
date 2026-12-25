//! What one ontology file states, as the domain keeps it: the ontology and its imports, named classes and their named
//! superclasses, existential restrictions, properties, individuals, labels and deprecations.

use std::collections::{HashMap, HashSet};

use kernel::model::graph::Severity;

/// The kind of a named property, in the order that settles a property stated with several: object, data, annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Object,
    Data,
    Annotation,
}

/// A property and the class its `rdfs:domain` names, when it names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub iri: String,
    pub kind: Kind,
    pub domain: Option<String>,
}

impl Property {
    /// Every property `kinds` names, once, in the order first stated, each with the least kind it was stated with and
    /// the class its domain names.
    #[must_use]
    pub fn fold(kinds: &[(String, Kind)], domains: &HashMap<String, String>) -> Vec<Self> {
        let least: HashMap<&str, Kind> = kinds.iter().fold(HashMap::new(), |mut least, (iri, kind)| {
            least.entry(iri).and_modify(|k| *k = (*k).min(*kind)).or_insert(*kind);
            least
        });
        let mut seen = HashSet::new();
        (kinds.iter())
            .filter(|(iri, _)| seen.insert(iri.as_str()))
            .map(|(iri, _)| Self {
                domain: domains.get(iri).cloned(),
                iri: iri.clone(),
                kind: least[iri.as_str()],
            })
            .collect()
    }
}

/// `class ⊑ ∃ property . filler`, every end named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restriction {
    pub class: String,
    pub property: String,
    pub filler: String,
}

/// One file's statements, each list in the order the file states it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The IRI the file declares as `owl:Ontology`.
    pub ontology: Option<String>,
    /// What it `owl:imports`.
    pub imports: Vec<String>,
    /// Every named class, declared or used as a superclass, first mention first.
    pub classes: Vec<String>,
    /// `(class, named superclass)`, in file order: the first of a class is its primary one.
    pub supers: Vec<(String, String)>,
    pub restrictions: Vec<Restriction>,
    pub properties: Vec<Property>,
    /// `(individual, class)` for every `rdf:type` to a named class that is not a vocabulary type.
    pub individuals: Vec<(String, String)>,
    /// `(term, label)`: the first `rdfs:label` or `skos:prefLabel` of a term.
    pub labels: Vec<(String, String)>,
    /// Terms marked `owl:deprecated true`.
    pub deprecated: Vec<String>,
    /// Triples read; axioms, in the syntaxes that have none.
    pub triples: usize,
    /// Superclass expressions the domain does not draw: intersections, unions, anonymous or universal fillers.
    pub dropped: usize,
    /// Why the file did not read to its end; what came before the fault is kept.
    pub error: Option<String>,
    /// Named classes the OWL 2 DL reasoner proves empty over the file and its imports inside the tree, sorted; empty when
    /// the scan does not reason.
    pub unsatisfiable: Vec<String>,
    /// Why the reasoner could not classify the file, when the scan reasons.
    pub unreasoned: Option<String>,
    /// The file states SHACL terms: it holds shapes.
    pub shapes: bool,
    /// The file's bytes, kept only when it holds shapes or individuals — what SHACL validates — and read again only
    /// when the tree holds shapes.
    pub statements: Option<Vec<u8>>,
    /// The file's bytes, kept only when the scan reasons: a file is classified with what it imports once the whole
    /// tree is read, then they are dropped.
    pub source: Option<Vec<u8>>,
}

/// One SHACL result over the tree: its focus node, the constraint component, and the path, value and message when it
/// has them; blank nodes shown anonymous.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    pub focus: String,
    pub component: String,
    pub path: Option<String>,
    pub value: Option<String>,
    pub severity: Severity,
    pub message: Option<String>,
}
