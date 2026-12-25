//! Every literal the ontology domain means something by.

use kernel::model::annotation::Aggregation;

/// The label of the tree's root: a container.
pub const TREE: &str = "Tree";
/// The label of an ontology file: a container.
pub const ONTOLOGY: &str = "Ontology";
/// The label of a class: a container, nested under its primary superclass.
pub const CLASS: &str = "Class";
/// The label of the unit a class holds: what its relations run between.
pub const TERM: &str = "Term";
/// The label of the unit holding an ontology's properties that name no domain.
pub const PROPERTIES: &str = "Properties";
/// The label of a property: an element of its domain's term.
pub const PROPERTY: &str = "Property";
/// The label of an individual: an element of its first class's term.
pub const INDIVIDUAL: &str = "Individual";

/// Id prefixes, one per kind: the IRI or path follows.
pub const TREE_ID: &str = "tree:";
pub const ONTOLOGY_ID: &str = "ontology:";
pub const CLASS_ID: &str = "class:";
pub const TERM_ID: &str = "term:";
pub const PROPERTIES_ID: &str = "properties:";
pub const PROPERTY_ID: &str = "property:";
pub const INDIVIDUAL_ID: &str = "individual:";
/// Characters an id escapes: `%` first, so an escape is never read twice; `#` keeps an IRI's fragment from minting
/// an id the core reserves.
pub const ESCAPES: [(&str, &str); 2] = [("%", "%25"), ("#", "%23")];

/// Edge labels.
pub const SUBCLASS: &str = "subclass";
pub const IMPORTS: &str = "imports";
pub const TYPE: &str = "type";

/// Traits.
pub const KIND: &str = "kind";
pub const IRI: &str = "iri";
pub const DEPRECATED: &str = "deprecated";
/// Individuals of a class past the cap: counted, not drawn.
pub const HIDDEN: &str = "hidden";
pub const TRIPLES: &str = "triples";
pub const DROPPED: &str = "dropped";
pub const ERROR: &str = "error";

/// The locator keys of a file.
pub const URI: &str = "uri";
pub const HASH: &str = "hash";

/// The words `kind` takes for a property.
pub const OBJECT: &str = "object";
pub const DATA: &str = "data";
pub const ANNOTATION: &str = "annotation";

/// Individuals drawn per class; the rest are counted in `hidden`.
pub const INDIVIDUALS: usize = 500;

/// The intrinsics namespace of this domain.
pub const NAME: &str = "ontology";
/// The version of the traits this domain writes.
pub const VERSION: &str = "1";
/// Who writes them.
pub const PROVENANCE: &str = concat!("ontology@", env!("CARGO_PKG_VERSION"));
/// How each trait rolls up a container.
pub const ROLLUP: [(&str, Aggregation); 3] = [
    (KIND, Aggregation::Set),
    (DEPRECATED, Aggregation::Any),
    (HIDDEN, Aggregation::Sum),
];

/// The theme the view asks the renderer for.
pub const THEME: &str = "blossom";

/// The vocabulary the adapter reads; `rdf` and `rdfs` terms come from the library.
pub const OWL: &str = "http://www.w3.org/2002/07/owl#";
pub const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
pub const OWL_IMPORTS: &str = "http://www.w3.org/2002/07/owl#imports";
pub const OWL_CLASS: &str = "http://www.w3.org/2002/07/owl#Class";
pub const OWL_NOTHING: &str = "http://www.w3.org/2002/07/owl#Nothing";
pub const OWL_OBJECT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#ObjectProperty";
pub const OWL_DATATYPE_PROPERTY: &str = "http://www.w3.org/2002/07/owl#DatatypeProperty";
pub const OWL_ANNOTATION_PROPERTY: &str = "http://www.w3.org/2002/07/owl#AnnotationProperty";
pub const OWL_DEPRECATED: &str = "http://www.w3.org/2002/07/owl#deprecated";
/// OWL 1 marks a deprecated term by its type.
pub const OWL_DEPRECATED_CLASS: &str = "http://www.w3.org/2002/07/owl#DeprecatedClass";
pub const OWL_DEPRECATED_PROPERTY: &str = "http://www.w3.org/2002/07/owl#DeprecatedProperty";
pub const OWL_ON_PROPERTY: &str = "http://www.w3.org/2002/07/owl#onProperty";
pub const OWL_SOME_VALUES_FROM: &str = "http://www.w3.org/2002/07/owl#someValuesFrom";
/// The largest cardinality the reasoner is handed: rustdl allocates per unit of a bound, and 10^6 aborts the process
/// (4 TB asked) where no unwind can catch it, so a file above the cap is not classified and says why.
pub const CARDINALITY_CAP: u64 = 1000;
pub const RDFS_CLASS: &str = "http://www.w3.org/2000/01/rdf-schema#Class";
pub const RDFS_SUB_CLASS_OF: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
/// The SHACL namespace: a file stating any of its terms holds shapes.
pub const SH: &str = "http://www.w3.org/ns/shacl#";
pub const RDF_PROPERTY: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#Property";
pub const SKOS_PREF_LABEL: &str = "http://www.w3.org/2004/02/skos/core#prefLabel";
/// Namespaces whose types are vocabulary, never a class an individual belongs to.
pub const VOCABULARIES: [&str; 3] = [
    OWL,
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
    "http://www.w3.org/2000/01/rdf-schema#",
];

/// The UTF-8 byte order mark, skipped before a file's syntax is read.
pub const BOM: &[u8] = b"\xEF\xBB\xBF";
/// The names of the syntaxes that are not RDF; `error` names them when the file is not read.
pub const FUNCTIONAL: &str = "OWL functional syntax";
pub const MANCHESTER: &str = "Manchester syntax";
pub const OBO: &str = "OBO";
pub const OWL_XML: &str = "OWL/XML";
/// How each syntax the domain does not read as RDF begins, and the word it is named by.
pub const FOREIGN: [(&str, &str); 7] = [
    ("Prefix(", FUNCTIONAL),
    ("Ontology(", FUNCTIONAL),
    ("Prefix:", MANCHESTER),
    ("Ontology:", MANCHESTER),
    ("format-version:", OBO),
    ("ontology:", OBO),
    ("<Ontology", OWL_XML),
];
/// How RDF/XML and JSON-LD begin; anything else is read as Turtle, which N-Triples is a subset of.
pub const XML: &str = "<";
pub const JSON: [&str; 2] = ["{", "["];

/// The extensions of the files a scan parses; which syntax each holds is read from its bytes.
pub const EXTENSIONS: [&str; 13] = [
    "owl", "rdf", "ttl", "nt", "n3", "nq", "trig", "jsonld", "xml", "owx", "omn", "ofn", "obo",
];

/// The words a reading is named by at the doors.
pub const CONTAINMENT: &str = "containment";
pub const LAYERS: &str = "layers";

/// Signal kinds and the titles their messages open with.
pub const SUBCLASS_CYCLE: &str = "subclass-cycle";
pub const TITLE_SUBCLASS_CYCLE: &str = "Classes that are their own superclass:";
pub const UNLABELLED: &str = "unlabelled";
pub const TITLE_UNLABELLED: &str = "Class with no rdfs:label or skos:prefLabel:";
pub const DEPRECATED_IN_USE: &str = "deprecated-in-use";
pub const TITLE_DEPRECATED_IN_USE: &str = "Deprecated class still a superclass or a filler:";
pub const UNSATISFIABLE: &str = "unsatisfiable";
pub const TITLE_UNSATISFIABLE: &str = "Class the OWL 2 DL reasoner proves empty:";
pub const UNREASONED: &str = "unreasoned";
/// The reasoner a cache entry was found by: the workspace pins rustdl to this version.
pub const REASONER: &str = "rustdl@0.8.0";
/// The keys of the reasoner's cache document.
pub const CACHE_STAMP: &str = "stamp";
pub const CACHE_CLOSURES: &str = "closures";
pub const CACHE_UNSATISFIABLE: &str = "unsatisfiable";
pub const CACHE_UNREASONED: &str = "unreasoned";
/// The cache's file name in the directory a scan writes into.
pub const CACHE_FILE: &str = "reason.json";
/// How an unreasoned file names the import that stopped its classification.
pub const IMPORTED: &str = "imports";
pub const TITLE_UNREASONED: &str = "File the OWL 2 DL reasoner could not classify:";
pub const SHACL_VIOLATION: &str = "shacl-violation";
pub const TITLE_SHACL_VIOLATION: &str = "SHACL result:";
pub const UNVALIDATED: &str = "unvalidated";
pub const TITLE_UNVALIDATED: &str = "The SHACL validator could not run over the tree:";
/// How a blank node is shown: its label is minted by the parser, so it is never named.
pub const ANONYMOUS: &str = "[]";
