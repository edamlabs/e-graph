//! A `graph/0.1` document as RDF and back: the `egraph:` vocabulary of [`crate::bank`].
//!
//! Edges are resources, not RDF-star: `QLever` has no RDF-star, so the only form the three engines all accept is a
//! plain resource per edge (`eg:from`, `eg:to`, `eg:label`, `eg:weight`) with a plain `eg:link` triple beside it.
//! Metrics, props and source ride as JSON text. Signals, annotations and intrinsics are refused, never dropped.

use std::collections::BTreeMap;

use egraph_core::model::graph::{Edge, Graph, Node, SCHEMA};
use oxigraph::model::vocab::rdf;
use oxigraph::model::{Literal, NamedNode, Triple};
use serde_json::Value;

use crate::bank::{self, Statement, Term};
use crate::build;
use crate::error::{Error, Result};
use crate::store::{Row, Triplestore};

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

/// The triples being written: one method per object kind, so the encoder reads as the vocabulary.
struct Sink(Vec<Triple>);

impl Sink {
    fn put(&mut self, subject: &NamedNode, predicate: Term, object: impl Into<oxigraph::model::Term>) -> Result<()> {
        self.0.push(Triple::new(subject.clone(), term(predicate)?, object));
        Ok(())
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
        self.0.push(Triple::new(subject.clone(), rdf::TYPE, term(class)?));
        Ok(())
    }
}

/// The triples of `graph`: a graph resource, a node resource per node, an edge resource and an `eg:link` per edge.
///
/// # Errors
/// The graph carries what the vocabulary has no term for, or an id is not an IRI once encoded.
pub fn encode(graph: &Graph) -> Result<Vec<Triple>> {
    refuse(graph)?;
    let mut out = Sink(Vec::with_capacity(graph.nodes.len() * 8 + graph.edges.len() * 9 + 4));
    let root = named(&bank::graph_iri())?;
    out.class(&root, Term::Graph)?;
    out.text(&root, Term::Schema, &graph.schema)?;
    graph.domain.iter().try_for_each(|d| out.text(&root, Term::Domain, d))?;
    graph.title.iter().try_for_each(|t| out.text(&root, Term::Title, t))?;
    for (seq, node) in graph.nodes.iter().enumerate() {
        let n = named(&bank::node_iri(&node.id))?;
        out.class(&n, Term::Node)?;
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
        node.source.iter().try_for_each(|v| out.json(&n, Term::Source, v))?;
    }
    for (index, edge) in graph.edges.iter().enumerate() {
        let e = named(&bank::edge_iri(index))?;
        let (from, to) = (named(&bank::node_iri(&edge.from))?, named(&bank::node_iri(&edge.to))?);
        out.class(&e, Term::Edge)?;
        out.int(&e, Term::Index, index)?;
        out.put(&e, Term::From, from.clone())?;
        out.put(&e, Term::To, to.clone())?;
        out.text(&e, Term::Label, &edge.label)?;
        out.put(&e, Term::Weight, Literal::from(edge.weight))?;
        edge.props.iter().try_for_each(|v| out.json(&e, Term::Props, v))?;
        out.put(&from, Term::Link, to)?;
    }
    Ok(out.0)
}

fn text<'a>(row: &'a Row, key: &str) -> Result<&'a str> {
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

/// The graph a store holds, read back through the statements of the bank.
///
/// # Errors
/// The store failed, or its content is not what [`encode`] writes.
pub fn decode(store: &dyn Triplestore) -> Result<Graph> {
    let meta = store.select(&Statement::Meta.render(""))?;
    let meta = meta
        .first()
        .ok_or_else(|| Error::Rdf("no eg:Graph resource in the store".into()))?;
    let schema = text(meta, "schema")?;
    if schema != SCHEMA {
        return Err(Error::Rdf(format!("schema {schema}, this driver reads {SCHEMA}")));
    }
    let nodes = store
        .select(&Statement::Nodes.render(""))?
        .iter()
        .map(|row| {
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
        })
        .collect::<Result<_>>()?;
    let edges = store
        .select(&Statement::Edges.render(""))?
        .iter()
        .map(|row| {
            Ok(Edge {
                from: text(row, "from")?.into(),
                to: text(row, "to")?.into(),
                label: text(row, "label")?.into(),
                weight: text(row, "weight")?
                    .parse()
                    .map_err(|_| Error::Sparql("a weight is not a number".into()))?,
                props: json(row, "props")?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(build::graph(
        meta.get("domain").cloned(),
        meta.get("title").cloned(),
        nodes,
        edges,
    ))
}
