//! Every literal that means something: the `egraph:` vocabulary, each SPARQL statement, the container images.

/// The namespace of the vocabulary, bound to `eg:` in every statement.
pub const NS: &str = "https://github.com/edamlabs/e-graph/ns/";

/// Vocabulary terms. The graph is one `eg:Graph`; nodes and edges are resources; a plain `eg:link` triple repeats every
/// edge from its source node to its target so that property paths can walk it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Term {
    Graph,
    Node,
    Edge,
    Schema,
    Domain,
    Title,
    Id,
    Seq,
    Label,
    Name,
    Parent,
    Metrics,
    Props,
    Source,
    Index,
    From,
    To,
    Weight,
    Link,
}

impl Term {
    /// The local name inside the namespace.
    #[must_use]
    pub const fn local(self) -> &'static str {
        match self {
            Self::Graph => "Graph",
            Self::Node => "Node",
            Self::Edge => "Edge",
            Self::Schema => "schema",
            Self::Domain => "domain",
            Self::Title => "title",
            Self::Id => "id",
            Self::Seq => "seq",
            Self::Label => "label",
            Self::Name => "name",
            Self::Parent => "parent",
            Self::Metrics => "metrics",
            Self::Props => "props",
            Self::Source => "source",
            Self::Index => "index",
            Self::From => "from",
            Self::To => "to",
            Self::Weight => "weight",
            Self::Link => "link",
        }
    }

    /// The absolute IRI.
    #[must_use]
    pub fn iri(self) -> String {
        format!("{NS}{}", self.local())
    }
}

/// The IRI base of the types a typed graph is written with: a class per node label, a predicate per edge type.
pub const TYPE_BASE: &str = "https://github.com/edamlabs/e-graph/ns/type/";

/// The named graph the Graph Store protocol writes into.
pub const DATA_GRAPH: &str = "https://github.com/edamlabs/e-graph/ns/data";

/// Where a scope's named graph sits under the IRI base: `<base>graph/<scope>`.
pub const SCOPE_SEGMENT: &str = "graph/";

/// The IRI of the one `eg:Graph` resource.
#[must_use]
pub fn graph_iri() -> String {
    format!("{NS}graph")
}

/// The IRI of the node `id`, percent-encoded outside the unreserved characters.
#[must_use]
pub fn node_iri(id: &str) -> String {
    let encoded: String = id
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("{NS}node/{encoded}")
}

/// The IRI of the edge at position `index`.
#[must_use]
pub fn edge_iri(index: usize) -> String {
    format!("{NS}edge/{index}")
}

/// The placeholder a statement holds where the caller's values go.
pub const SLOT: &str = "{slot}";

/// The placeholder before `WHERE`: the dataset clause (`FROM <graph>`) of a read, empty for the store's own default.
pub const DATASET: &str = "{dataset}";

/// Every SPARQL statement the driver runs. A statement is a member of this bank, never an inline string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Statement {
    /// Graph-level values: schema, domain, title.
    Meta,
    /// Nodes in their original order, parent resolved to its id.
    Nodes,
    /// Edges in their original order, ends resolved to ids.
    Edges,
    /// The ids one step out of the node IRIs listed in `{slot}`, following the edge direction.
    Step,
    /// The ids one step out of the node IRIs listed in `{slot}`, ignoring the edge direction.
    StepUndirected,
    /// The ids reachable from the node IRI in `{slot}` by any number of edges, itself included: a property path.
    Reach,
    /// How many triples the store holds.
    Count,
    /// The ids joined by the predicate in `{kind}` between instances of the classes in `{from}` and `{to}`: IRIs.
    Linked,
    /// How many instances the class in `{class}` has.
    CountClass,
    /// How many pairs of nodes the predicate in `{kind}` joins.
    CountPredicate,
    /// How many `eg:Node` resources the graph holds.
    CountNodes,
    /// How many `eg:Edge` resources the graph holds.
    CountEdges,
    /// The nodes whose IRIs `{slot}` lists, as `Nodes` returns them.
    NodesOf,
    /// The edges out of the nodes whose IRIs `{slot}` lists, as `Edges` returns them: the client keeps those that stay
    /// in its set, since a second `VALUES` of the set is joined as a product before it filters.
    EdgesFrom,
    /// `?from` and `?id` one step out of the node IRIs in `{slot}` along `{via}`: `eg:link`, or a type's predicate.
    HopOut,
    /// `?from` and `?id` one step into the node IRIs in `{slot}`.
    HopIn,
    /// `?from` and `?id` one step from the node IRIs in `{slot}`, either way.
    HopBoth,
    /// One row if the node IRI in `{slot}` reaches the one in `{ends}` by any number of edges: a property path.
    Reachable,
    /// [`Self::Linked`] where the node at the end is named `{name}`, a string literal.
    LinkedNamed,
}

impl Statement {
    /// The statement text, `eg:` bound by the preamble `render` adds.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Meta => {
                "SELECT ?schema ?domain ?title {dataset}WHERE { ?g a eg:Graph ; eg:schema ?schema . \
                 OPTIONAL { ?g eg:domain ?domain } OPTIONAL { ?g eg:title ?title } }"
            }
            Self::Nodes => {
                "SELECT ?id ?label ?name ?parent ?metrics ?props ?source {dataset}WHERE { \
                 ?n a eg:Node ; eg:seq ?seq ; eg:id ?id ; eg:label ?label ; eg:name ?name . \
                 OPTIONAL { ?n eg:parent ?p . ?p eg:id ?parent } \
                 OPTIONAL { ?n eg:metrics ?metrics } OPTIONAL { ?n eg:props ?props } \
                 OPTIONAL { ?n eg:source ?source } } ORDER BY ?seq"
            }
            Self::Edges => {
                "SELECT ?from ?to ?label ?weight ?props {dataset}WHERE { \
                 ?e a eg:Edge ; eg:index ?index ; eg:from ?f ; eg:to ?t ; eg:label ?label ; eg:weight ?weight . \
                 ?f eg:id ?from . ?t eg:id ?to . OPTIONAL { ?e eg:props ?props } } ORDER BY ?index"
            }
            Self::Step => "SELECT DISTINCT ?id {dataset}WHERE { VALUES ?s { {slot} } ?s eg:link ?o . ?o eg:id ?id }",
            Self::StepUndirected => {
                "SELECT DISTINCT ?id {dataset}WHERE { VALUES ?s { {slot} } \
                 { ?s eg:link ?o } UNION { ?o eg:link ?s } ?o eg:id ?id }"
            }
            Self::Reach => "SELECT DISTINCT ?id {dataset}WHERE { {slot} eg:link* ?o . ?o eg:id ?id }",
            Self::Count => "SELECT (COUNT(*) AS ?count) WHERE { ?s ?p ?o }",
            Self::Linked => {
                "SELECT DISTINCT ?from ?to {dataset}WHERE { ?f a <{from}> ; eg:id ?from . ?f <{kind}> ?t . \
                 ?t a <{to}> ; eg:id ?to }"
            }
            Self::CountClass => "SELECT (COUNT(DISTINCT ?n) AS ?count) {dataset}WHERE { ?n a <{class}> }",
            Self::CountPredicate => "SELECT (COUNT(*) AS ?count) {dataset}WHERE { ?f <{kind}> ?t }",
            Self::NodesOf => {
                "SELECT ?id ?label ?name ?parent ?metrics ?props ?source {dataset}WHERE { VALUES ?n { {slot} } \
                 ?n a eg:Node ; eg:id ?id ; eg:label ?label ; eg:name ?name . \
                 OPTIONAL { ?n eg:parent ?p . ?p eg:id ?parent } \
                 OPTIONAL { ?n eg:metrics ?metrics } OPTIONAL { ?n eg:props ?props } \
                 OPTIONAL { ?n eg:source ?source } }"
            }
            Self::EdgesFrom => {
                "SELECT ?from ?to ?label ?weight ?props {dataset}WHERE { VALUES ?f { {slot} } \
                 ?e a eg:Edge ; eg:from ?f ; eg:to ?t ; eg:label ?label ; eg:weight ?weight . \
                 ?f eg:id ?from . ?t eg:id ?to . OPTIONAL { ?e eg:props ?props } }"
            }
            Self::HopOut => {
                "SELECT DISTINCT ?from ?id {dataset}WHERE { VALUES ?s { {slot} } ?s {via} ?o . ?s eg:id ?from . ?o eg:id ?id }"
            }
            Self::HopIn => {
                "SELECT DISTINCT ?from ?id {dataset}WHERE { VALUES ?s { {slot} } ?o {via} ?s . ?s eg:id ?from . ?o eg:id ?id }"
            }
            Self::HopBoth => {
                "SELECT DISTINCT ?from ?id {dataset}WHERE { VALUES ?s { {slot} } \
                 { ?s {via} ?o } UNION { ?o {via} ?s } ?s eg:id ?from . ?o eg:id ?id }"
            }
            Self::Reachable => {
                "SELECT ?reached {dataset}WHERE { {slot} eg:link+ {ends} BIND(true AS ?reached) } LIMIT 1"
            }
            Self::LinkedNamed => {
                "SELECT DISTINCT ?from ?to {dataset}WHERE { ?f a <{from}> ; eg:id ?from . ?f <{kind}> ?t . \
                 ?t a <{to}> ; eg:id ?to ; eg:name {name} }"
            }
            Self::CountNodes => "SELECT (COUNT(*) AS ?count) {dataset}WHERE { ?n a eg:Node }",
            Self::CountEdges => "SELECT (COUNT(*) AS ?count) {dataset}WHERE { ?e a eg:Edge }",
        }
    }

    /// A counting statement ready to send, its `{class}` or `{kind}` bound to an IRI that comes from a mapping.
    #[must_use]
    pub fn counted(self, dataset: Option<&str>, iri: &str) -> String {
        self.render_in("", dataset)
            .replace("{class}", iri)
            .replace("{kind}", iri)
    }

    /// The statement ready to send against the store's own default graph.
    #[must_use]
    pub fn render(self, slot: &str) -> String {
        self.render_in(slot, None)
    }

    /// The statement ready to send: the prefix, then the text with `slot` in place, reading `dataset` (the named graph
    /// of a scope) as its default graph, or the store's own when there is none.
    #[must_use]
    pub fn render_in(self, slot: &str, dataset: Option<&str>) -> String {
        let from = dataset.map_or_else(String::new, |graph| format!("FROM <{graph}> "));
        format!(
            "PREFIX eg: <{NS}>\n{}",
            self.text().replace(SLOT, slot).replace(DATASET, &from)
        )
    }

    /// [`Statement::Linked`] ready to send, its three IRIs bound; they come from a mapping, never from raw text.
    #[must_use]
    pub fn linked(dataset: Option<&str>, from: &str, kind: &str, to: &str) -> String {
        Self::Linked
            .render_in("", dataset)
            .replace("{from}", from)
            .replace("{kind}", kind)
            .replace("{to}", to)
    }
}

/// The placeholder for the second list of node IRIs a statement takes.
pub const ENDS: &str = "{ends}";

/// The placeholder for the predicate a hop follows.
pub const VIA: &str = "{via}";

/// The placeholder for a string literal a statement compares a name with.
pub const NAME: &str = "{name}";

/// `text` as a SPARQL string literal: the quote, the backslash and the two line terminators escaped, as the grammar
/// requires; nothing else can end the literal early.
#[must_use]
pub fn literal(text: &str) -> String {
    let escaped: String = text
        .chars()
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            '\n' => vec!['\\', 'n'],
            '\r' => vec!['\\', 'r'],
            other => vec![other],
        })
        .collect();
    format!("\"{escaped}\"")
}

/// A write the driver sends to a store that takes SPARQL updates, the bank's other half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// Empties the named graph in `{graph}`, and no other: a graph that is not there is not an error.
    DropGraph,
    /// Empties the default graph.
    DropDefault,
}

impl Update {
    /// The update text, `{graph}` unbound.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::DropGraph => "DROP SILENT GRAPH <{graph}>",
            Self::DropDefault => "DROP SILENT DEFAULT",
        }
    }
}

/// The three stores the family is tried against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Engine {
    Oxigraph,
    Qlever,
    Fuseki,
}

impl Engine {
    /// The name on the command line and in `result.json`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Oxigraph => "oxigraph",
            Self::Qlever => "qlever",
            Self::Fuseki => "fuseki",
        }
    }
}

/// The OWL words the converter reads; `rdf` and `rdfs` come from the library.
pub const OWL_CLASS: &str = "http://www.w3.org/2002/07/owl#Class";
/// The file extension of an OWL document: RDF/XML by convention.
pub const OWL_EXTENSION: &str = "owl";
/// `owl:deprecated`.
pub const OWL_DEPRECATED: &str = "http://www.w3.org/2002/07/owl#deprecated";
/// `owl:onProperty`.
pub const OWL_ON_PROPERTY: &str = "http://www.w3.org/2002/07/owl#onProperty";
/// `owl:someValuesFrom`.
pub const OWL_SOME_VALUES_FROM: &str = "http://www.w3.org/2002/07/owl#someValuesFrom";
/// The label of every class node an ontology yields.
pub const CLASS_LABEL: &str = "Class";
/// The label of the edge a second superclass becomes.
pub const SUBCLASS_LABEL: &str = "subclass";
/// The embedded engine's version, pinned in the workspace manifest.
pub const OXIGRAPH_VERSION: &str = "0.5.14";
/// The algorithms of the bench contract; SPARQL has a form for the first only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Algorithm {
    Bfs,
    Scc,
    Wcc,
    Pagerank,
    Cdlp,
    Louvain,
    Layers,
    Sssp,
    Lcc,
}

impl Algorithm {
    /// The name on the command line and in `result.json`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bfs => "bfs",
            Self::Scc => "scc",
            Self::Wcc => "wcc",
            Self::Pagerank => "pagerank",
            Self::Cdlp => "cdlp",
            Self::Louvain => "louvain",
            Self::Layers => "layers",
            Self::Sssp => "sssp",
            Self::Lcc => "lcc",
        }
    }
}

/// The container image of `QLever` (index builder and server share it).
pub const QLEVER_IMAGE: &str =
    "adfreiburg/qlever@sha256:0feb9ac22d7b8651e98ef3323fcae7db64a35fd13669124352d4374a8d944991";
/// The container image of Apache Jena Fuseki.
pub const FUSEKI_IMAGE: &str =
    "secoresearch/fuseki@sha256:bf22125520cd0141555413cbf8bfc9273967235ee78c74e811621b996058b8a1";
/// The host port `QLever` answers on; 45xxx is this project's range.
pub const QLEVER_PORT: u16 = 45701;
/// The host port Fuseki answers on.
pub const FUSEKI_PORT: u16 = 45702;
/// Container names: the only ones this driver ever touches.
pub const QLEVER_CONTAINER: &str = "egraph-bench-qlever";
/// Container name of `QLever`'s index builder.
pub const QLEVER_BUILDER: &str = "egraph-bench-qlever-index";
/// Container name of Fuseki.
pub const FUSEKI_CONTAINER: &str = "egraph-bench-fuseki";
/// Container name of Fuseki's offline loader.
pub const FUSEKI_LOADER: &str = "egraph-bench-fuseki-load";
/// The Jena tool that loads a file into the TDB1 dataset the image serves.
pub const LOADER_CLASS: &str = "tdb.tdbloader";
/// The classpath of the Jena tools in the Fuseki image; the JVM expands the wildcard itself.
pub const LOADER_CLASSPATH: &str = "/jena-fuseki/fuseki-server.jar:/javalibs/*";

/// Graphalytics value of a vertex the search never reaches.
pub const UNREACHED: i64 = i64::MAX;
/// The label every vertex of a Graphalytics dataset carries in the graph.
pub const VERTEX_LABEL: &str = "Vertex";
/// The label every edge of a Graphalytics dataset carries in the graph.
pub const EDGE_LABEL: &str = "edge";
/// The schema tag of an arm's result.
pub const BENCH_SCHEMA: &str = "bench/1";
/// The name of the arm in `result.json`.
pub const ARM: &str = "egraph-sparql";
