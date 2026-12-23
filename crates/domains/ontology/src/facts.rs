//! What one ontology file states, as the domain keeps it: the ontology and its imports, named classes and their named
//! superclasses, existential restrictions, properties, individuals, labels and deprecations.

/// The kind of a named property.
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
    /// Triples read.
    pub triples: usize,
    /// Superclass expressions the domain does not draw: intersections, unions, anonymous or universal fillers.
    pub dropped: usize,
    /// Why the file did not read to its end; what came before the fault is kept.
    pub error: Option<String>,
    /// Named classes the OWL 2 DL reasoner proves empty, sorted; empty when the scan does not reason.
    pub unsatisfiable: Vec<String>,
    /// Why the reasoner could not classify the file, when the scan reasons.
    pub unreasoned: Option<String>,
}
