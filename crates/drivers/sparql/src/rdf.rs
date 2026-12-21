//! A `graph/0.1` document as RDF and back: the `egraph:` vocabulary of [`crate::bank`].
//!
//! Edges are resources, not RDF-star: `QLever` has no RDF-star, so the only form the three engines all accept is a
//! plain resource per edge (`eg:from`, `eg:to`, `eg:label`, `eg:weight`) with a plain `eg:link` triple beside it.
//! Metrics, props and source ride as JSON text. Signals, annotations and intrinsics are refused, never dropped.

use std::collections::{BTreeMap, BTreeSet};

use kernel::model::graph::{Edge, Graph, Node, SCHEMA};
use oxigraph::model::vocab::rdf;
use oxigraph::model::{GraphName, Literal, NamedNode, Triple};
use port::{Mode, Names};
use serde_json::Value;

use crate::bank::{self, Statement, Term};
use crate::build;
use crate::error::{Error, Result};
use crate::mapping::Mapping;
use crate::store::{Row, Triples, Triplestore};

fn named(iri: &str) -> Result<NamedNode> {
    NamedNode::new(iri).map_err(|e| Error::Rdf(format!("{iri}: {e}")))
}

fn term(term: Term) -> Result<NamedNode> {
    named(&term.iri())
}

fn refuse(graph: &Graph) -> Result<()> {
    let carried = [
        (!graph.signals.is_empty(), "signals"),
        (graph.intrinsics.is_some(), "intrinsics"),
        (!graph.namespaces.is_empty(), "namespaces"),
        (!graph.annotations.is_empty(), "annotations"),
        (!graph.annotation_errors.is_empty(), "annotationErrors"),
        (graph.nodes.iter().any(|n| !n.traits.is_empty()), "node traits"),
    ];
    let found: Vec<&str> = carried
        .iter()
        .filter(|(present, _)| *present)
        .map(|(_, name)| *name)
        .collect();
    if found.is_empty() {
        Ok(())
    } else {
        Err(Error::Unsupported(format!(
            "the RDF form does not carry {}",
            found.join(", ")
        )))
    }
}

/// The triples of one resource being written: one method per object kind, so the encoder reads as the vocabulary. A
/// failure ends the resource with its error as the last item.
#[derive(Default)]
struct Sink(Vec<Result<Triple>>);

impl Sink {
    fn put(&mut self, subject: &NamedNode, predicate: Term, object: impl Into<oxigraph::model::Term>) -> Result<()> {
        self.0.push(Ok(Triple::new(subject.clone(), term(predicate)?, object)));
        Ok(())
    }

    fn raw(&mut self, triple: Triple) {
        self.0.push(Ok(triple));
    }

    fn finish(mut self, outcome: Result<()>) -> std::vec::IntoIter<Result<Triple>> {
        outcome.err().into_iter().for_each(|error| self.0.push(Err(error)));
        self.0.into_iter()
    }

    fn text(&mut self, subject: &NamedNode, predicate: Term, value: &str) -> Result<()> {
        self.put(subject, predicate, Literal::from(value))
    }

    fn json(&mut self, subject: &NamedNode, predicate: Term, value: &impl serde::Serialize) -> Result<()> {
        self.text(subject, predicate, &serde_json::to_string(value)?)
    }

    fn int(&mut self, subject: &NamedNode, predicate: Term, value: usize) -> Result<()> {
        let value = i64::try_from(value).map_err(|e| Error::Graph(e.to_string()))?;
        self.put(subject, predicate, Literal::from(value))
    }

    fn class(&mut self, subject: &NamedNode, class: Term) -> Result<()> {
        self.raw(Triple::new(subject.clone(), rdf::TYPE, term(class)?));
        Ok(())
    }
}

/// The triples of `graph`: a graph resource, a node resource per node, an edge resource and an `eg:link` per edge.
/// Typed, each node is also an instance of its label's class and each edge also a triple of its type's predicate.
///
/// # Errors
/// The graph carries what the vocabulary has no term for, an id is not an IRI once encoded, or typed, two labels
/// share a name (a node and an edge too, as one base holds both) or the base is not an IRI.
pub fn encode(graph: &Graph, mapping: &Mapping) -> Result<Vec<Triple>> {
    triples(graph, mapping)?.collect()
}

/// [`encode`] as it is made: the triples of one resource at a time, each when pulled, so a store that writes as it
/// reads holds one resource beside the graph. What [`encode`] refuses up front is refused here before the first
/// triple; an id or a base that is not an IRI is the error item of the resource it names, and ends the stream.
///
/// # Errors
/// The graph carries what the vocabulary has no term for, or typed, two labels share a name (a node and an edge too).
pub fn triples<'g>(graph: &'g Graph, mapping: &'g Mapping) -> Result<Triples<'g>> {
    refuse(graph)?;
    (mapping.mode == Mode::Typed)
        .then(|| Names::of(graph, None).and_then(|names| names.disjoint()))
        .transpose()?;
    let mut head = Sink::default();
    let outcome = fill_graph(&mut head, graph);
    Ok(Box::new(
        head.finish(outcome)
            .chain(graph.nodes.iter().enumerate().flat_map(move |(seq, node)| {
                let mut out = Sink::default();
                let outcome = fill_node(&mut out, mapping, seq, node);
                out.finish(outcome)
            }))
            .chain(graph.edges.iter().enumerate().flat_map(move |(index, edge)| {
                let mut out = Sink::default();
                let outcome = fill_edge(&mut out, mapping, index, edge);
                out.finish(outcome)
            })),
    ))
}

/// Triples already in hand, as the port takes them.
pub fn held(triples: Vec<Triple>) -> Triples<'static> {
    Box::new(triples.into_iter().map(Ok))
}

fn fill_graph(out: &mut Sink, graph: &Graph) -> Result<()> {
    let root = named(&bank::graph_iri())?;
    out.class(&root, Term::Graph)?;
    out.text(&root, Term::Schema, &graph.schema)?;
    graph.domain.iter().try_for_each(|d| out.text(&root, Term::Domain, d))?;
    graph.title.iter().try_for_each(|t| out.text(&root, Term::Title, t))
}

fn fill_node(out: &mut Sink, mapping: &Mapping, seq: usize, node: &Node) -> Result<()> {
    let n = named(&bank::node_iri(&node.id))?;
    out.class(&n, Term::Node)?;
    (mapping.mode == Mode::Typed)
        .then(|| mapping.class(&node.label).and_then(|class| named(&class)))
        .transpose()?
        .into_iter()
        .for_each(|class| out.raw(Triple::new(n.clone(), rdf::TYPE, class)));
    out.text(&n, Term::Id, &node.id)?;
    out.int(&n, Term::Seq, seq)?;
    out.text(&n, Term::Label, &node.label)?;
    out.text(&n, Term::Name, &node.name)?;
    node.parent
        .iter()
        .try_for_each(|p| named(&bank::node_iri(p)).and_then(|p| out.put(&n, Term::Parent, p)))?;
    (!node.metrics.is_empty())
        .then(|| out.json(&n, Term::Metrics, &node.metrics))
        .transpose()?;
    node.props.iter().try_for_each(|v| out.json(&n, Term::Props, v))?;
    node.source.iter().try_for_each(|v| out.json(&n, Term::Source, v))
}

fn fill_edge(out: &mut Sink, mapping: &Mapping, index: usize, edge: &Edge) -> Result<()> {
    let e = named(&bank::edge_iri(index))?;
    let (from, to) = (named(&bank::node_iri(&edge.from))?, named(&bank::node_iri(&edge.to))?);
    out.class(&e, Term::Edge)?;
    out.int(&e, Term::Index, index)?;
    out.put(&e, Term::From, from.clone())?;
    out.put(&e, Term::To, to.clone())?;
    out.text(&e, Term::Label, &edge.label)?;
    out.put(&e, Term::Weight, Literal::from(edge.weight))?;
    edge.props.iter().try_for_each(|v| out.json(&e, Term::Props, v))?;
    (mapping.mode == Mode::Typed)
        .then(|| mapping.predicate(&edge.label).and_then(|predicate| named(&predicate)))
        .transpose()?
        .into_iter()
        .for_each(|predicate| out.raw(Triple::new(from.clone(), predicate, to.clone())));
    out.put(&from, Term::Link, to)
}

/// The graph written into the store: flat, it replaces the whole store (the bench owns it); typed, it replaces the
/// named graph of the mapping's scope and nothing else, so the user's own graphs and the other scopes stay.
///
/// # Errors
/// [`encode`] refused the graph, the mapping is typed and has no scope, or the store failed.
pub fn ingest(store: &mut dyn Triplestore, graph: &Graph, mapping: &Mapping) -> Result<()> {
    put(store, triples(graph, mapping)?, mapping)
}

/// [`ingest`] for triples already made.
///
/// # Errors
/// The mapping is typed and has no scope, or the store failed.
pub fn put(store: &mut dyn Triplestore, triples: Triples<'_>, mapping: &Mapping) -> Result<()> {
    match mapping.graph()? {
        None => store.load(triples),
        Some(name) => store.replace(GraphName::NamedNode(named(&name)?), triples),
    }
}

/// The named graph a scoped mapping writes, as the store takes it.
///
/// # Errors
/// The mapping is flat or has no scope.
pub fn named_graph(mapping: &Mapping) -> Result<GraphName> {
    let iri = mapping.graph()?.ok_or(Error::NoScope)?;
    Ok(GraphName::NamedNode(named(&iri)?))
}

/// The pairs of ids joined by an edge of a type between nodes of two labels, as the document names them.
///
/// # Errors
/// The mapping is flat, a label has no name, or the store failed the statement.
pub fn linked(
    store: &dyn Triplestore,
    mapping: &Mapping,
    from: &str,
    kind: &str,
    to: &str,
) -> Result<BTreeSet<(String, String)>> {
    (mapping.mode == Mode::Typed)
        .then_some(())
        .ok_or_else(|| Error::Unsupported("the flat mapping has no classes or predicates to ask for".into()))?;
    let statement = Statement::linked(
        mapping.graph()?.as_deref(),
        &mapping.class(from)?,
        &mapping.predicate(kind)?,
        &mapping.class(to)?,
    );
    store
        .select(&statement)?
        .iter()
        .map(|row| Ok((text(row, "from")?.to_owned(), text(row, "to")?.to_owned())))
        .collect()
}

pub(crate) fn text<'a>(row: &'a Row, key: &str) -> Result<&'a str> {
    row.get(key)
        .map(String::as_str)
        .ok_or_else(|| Error::Sparql(format!("a solution lacks ?{key}")))
}

fn json(row: &Row, key: &str) -> Result<Option<Value>> {
    row.get(key)
        .map(|s| serde_json::from_str(s))
        .transpose()
        .map_err(Error::from)
}

/// The node a row of [`Statement::Nodes`] describes.
///
/// # Errors
/// A column that is missing or is not the JSON it should be.
pub fn node_of(row: &Row) -> Result<Node> {
    Ok(Node {
        metrics: row
            .get("metrics")
            .map(|s| serde_json::from_str::<BTreeMap<String, f64>>(s))
            .transpose()?
            .unwrap_or_default(),
        props: json(row, "props")?,
        source: json(row, "source")?,
        ..build::node(
            text(row, "id")?,
            text(row, "label")?,
            text(row, "name")?,
            row.get("parent").cloned(),
        )
    })
}

/// The edge a row of [`Statement::Edges`] describes.
///
/// # Errors
/// A column that is missing or is not the value it should be.
pub fn edge_of(row: &Row) -> Result<Edge> {
    Ok(Edge {
        from: text(row, "from")?.into(),
        to: text(row, "to")?.into(),
        label: text(row, "label")?.into(),
        weight: text(row, "weight")?
            .parse()
            .map_err(|_| Error::Sparql("a weight is not a number".into()))?,
        props: json(row, "props")?,
    })
}

/// The graph a store holds, read back through the statements of the bank: the named graph `dataset` (a scope's), or
/// the store's own default when there is none.
///
/// # Errors
/// The store failed, or its content is not what [`encode`] writes.
pub fn decode(store: &dyn Triplestore, dataset: Option<&str>) -> Result<Graph> {
    let meta = store.select(&Statement::Meta.render_in("", dataset))?;
    let meta = meta
        .first()
        .ok_or_else(|| Error::Rdf("no eg:Graph resource in the store".into()))?;
    let schema = text(meta, "schema")?;
    if schema != SCHEMA {
        return Err(Error::Rdf(format!("schema {schema}, this driver reads {SCHEMA}")));
    }
    let nodes = store
        .select(&Statement::Nodes.render_in("", dataset))?
        .iter()
        .map(node_of)
        .collect::<Result<_>>()?;
    let edges = store
        .select(&Statement::Edges.render_in("", dataset))?
        .iter()
        .map(edge_of)
        .collect::<Result<_>>()?;
    Ok(build::graph(
        meta.get("domain").cloned(),
        meta.get("title").cloned(),
        nodes,
        edges,
    ))
}
