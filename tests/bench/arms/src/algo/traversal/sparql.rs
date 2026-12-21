//! traversal on sparql: the statements it runs and the definition it computes.
//!
//! SPARQL 1.1 has no graph algorithm, and a property path (`eg:link+`, `eg:link*`) says which nodes a path reaches,
//! never how long the shortest one is. Breadth-first depth is therefore level-synchronous and client-driven: the
//! engine is the neighbour oracle, one `Step` per level over the frontier; the source is at depth 0, a vertex first
//! returned by level `n` is at depth `n`, one never returned is unreached. `Reach` is the property-path form, which
//! names the vertices a depth may exist for and checks the loop; it computes no depth.

/// The sparql statements of traversal, by what they compute. `{slot}` takes node IRIs, `{dataset}` the `FROM` clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparqlTraversalStatement {
    /// The ids one step out of the node IRIs listed in `{slot}`, following the edge direction.
    Step,
    /// The ids one step out of the node IRIs listed in `{slot}`, ignoring the edge direction.
    StepUndirected,
    /// The ids reachable from the node IRI in `{slot}` by any number of edges, itself included: a property path.
    Reach,
}

impl SparqlTraversalStatement {
    /// The statement text, before the prefix and the slots are bound.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Step => "SELECT DISTINCT ?id {dataset}WHERE { VALUES ?s { {slot} } ?s eg:link ?o . ?o eg:id ?id }",
            Self::StepUndirected => {
                "SELECT DISTINCT ?id {dataset}WHERE { VALUES ?s { {slot} } \
                 { ?s eg:link ?o } UNION { ?o eg:link ?s } ?o eg:id ?id }"
            }
            Self::Reach => "SELECT DISTINCT ?id {dataset}WHERE { {slot} eg:link* ?o . ?o eg:id ?id }",
        }
    }
}
