//! Neo4j's offline importer: the two files `neo4j-admin database import full` reads.
//!
//! The importer builds a whole database from nothing and refuses one that exists, so it cannot honour a scope inside a
//! database that is someone else's: the typed graph it writes is one scope (`EGraph` marker, `scope`, `id`) of a
//! database that is new. Staging needs no server; the import runs with the server stopped, and the constraint on
//! `(scope, id)` is created once the server is up ([`crate::engine::neo4j::Neo4jDriver::index`]).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use kernel::model::graph::Graph;

use crate::bank::admin::AdminFile;
use crate::bank::typed::MARKER;
use crate::error::{Error, Result};
use crate::ingest::csv;
use crate::ingest::flat::{EdgeRow, NodeRow};
use crate::mapping::Mapping;

/// How much was staged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Staged {
    pub nodes: usize,
    pub edges: usize,
}

fn create(dir: &Path, file: AdminFile) -> Result<BufWriter<File>> {
    let mut out = BufWriter::with_capacity(1 << 20, File::create(dir.join(file.name()))?);
    writeln!(out, "{}", file.header())?;
    Ok(out)
}

/// Writes `nodes.csv` and `relationships.csv` into `dir`: every value quoted (an empty name is an empty string), an
/// absent `parent`, `props` or `source` empty and bare, which the importer reads as no property.
///
/// # Errors
/// The mapping is flat or has no scope, a label has no name or shares it, a value cannot be written as JSON, or a
/// file cannot be written.
pub fn stage(mapping: &Mapping, graph: &Graph, dir: &Path) -> Result<Staged> {
    let names = mapping.names(graph)?;
    let scope = mapping.scope()?.as_str();
    let mut nodes = create(dir, AdminFile::Nodes)?;
    for node in &graph.nodes {
        let row = NodeRow::of(node)?;
        let label = names
            .node(&node.label)
            .ok_or_else(|| Error::Dangling(node.id.clone()))?;
        csv::row(
            &mut nodes,
            &[
                Some(&row.id),
                Some(scope),
                Some(&row.label),
                Some(&row.name),
                row.parent.as_deref(),
                Some(&row.metrics),
                row.props.as_deref(),
                row.source.as_deref(),
                Some(&row.traits),
                Some(&format!("{MARKER};{label}")),
            ],
            "",
        )?;
    }
    nodes.flush()?;
    let mut edges = create(dir, AdminFile::Relationships)?;
    for edge in &graph.edges {
        let row = EdgeRow::of(edge)?;
        let kind = names
            .edge(&edge.label)
            .ok_or_else(|| Error::Dangling(edge.label.clone()))?;
        csv::row(
            &mut edges,
            &[
                Some(&row.from),
                Some(&row.to),
                Some(kind.as_str()),
                Some(&row.label),
                Some(&row.weight.to_string()),
                row.props.as_deref(),
            ],
            "",
        )?;
    }
    edges.flush()?;
    Ok(Staged {
        nodes: graph.nodes.len(),
        edges: graph.edges.len(),
    })
}
