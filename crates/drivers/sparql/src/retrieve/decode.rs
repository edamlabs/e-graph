//! What a store holds, read back: the graph, the pairs an edge joins, and a node or edge from a row of the bank.

use std::collections::{BTreeMap, BTreeSet};

use kernel::model::graph::{Edge, Graph, Node, SCHEMA};
use port::mode::Mode;
use serde_json::Value;

use crate::bank::Statement;
use crate::build;
use crate::error::{Error, Result};
use crate::mapping::Mapping;
use crate::store::{Row, Triplestore};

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
