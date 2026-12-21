//! Memgraph's `LOAD CSV`: a file per label and per group of edges, read by the running server.
//!
//! A label or a type cannot be a parameter, so each file is loaded by a statement of its own (`bank::memgraph`); the
//! server reads the files from its own filesystem, so the directory must be visible to it at the same path.
//! `LOAD CSV` reads every value as text: an empty field is an empty string, so absent values are written as a marker
//! that `NULLIF` is told reads as null, and a value that is the marker is refused.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::btree_map::Entry;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use kernel::model::graph::Graph;
use port::names::Ident;

pub use crate::bank::memgraph::ABSENT;
use crate::error::{Error, Result};
use crate::ingest::csv;
use crate::ingest::flat::{EdgeRow, NodeRow};
use crate::mapping::Mapping;

const NODE_HEADER: &str = "id,label,name,parent,metrics,props,source,traits";
const EDGE_HEADER: &str = "from,to,label,weight,props";

/// The edges of one type between the nodes of two labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeFile {
    pub kind: Ident,
    pub from: Ident,
    pub to: Ident,
    pub path: PathBuf,
}

/// What was staged, in a stable order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub nodes: Vec<(Ident, PathBuf)>,
    pub edges: Vec<EdgeFile>,
}

fn create(path: &Path, header: &str) -> Result<BufWriter<File>> {
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
    writeln!(out, "{header}")?;
    Ok(out)
}

/// ### Measured on Memgraph 3.15: `LOAD CSV` drops a line break inside a quoted value, so a value that has one is refused.
fn refuse(cells: &[Option<&str>]) -> Result<()> {
    cells.iter().flatten().try_for_each(|text| match *text {
        ABSENT => Err(Error::Absent((*text).to_owned())),
        broken if broken.contains(['\n', '\r']) => Err(Error::Multiline(broken.to_owned())),
        _ => Ok(()),
    })
}

/// Writes the files into `dir`; the scope is a parameter of the statements, not a column.
///
/// # Errors
/// The mapping is flat or has no scope, a label has no name or shares it, an edge names a node the graph lacks, a value
/// is the absent marker or cannot be written as JSON, or a file cannot be written.
pub fn stage(mapping: &Mapping, graph: &Graph, dir: &Path) -> Result<Staged> {
    let names = mapping.names(graph)?;
    mapping.scope()?;
    let mut by_label: BTreeMap<Ident, (PathBuf, BufWriter<File>)> = BTreeMap::new();
    let mut label_of: HashMap<&str, &Ident> = HashMap::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        let label = names
            .node(&node.label)
            .ok_or_else(|| Error::Dangling(node.id.clone()))?;
        label_of.insert(node.id.as_str(), label);
        let (_, out) = match by_label.entry(label.clone()) {
            Entry::Occupied(held) => held.into_mut(),
            Entry::Vacant(free) => {
                let path = dir.join(format!("nodes-{label}.csv"));
                let out = create(&path, NODE_HEADER)?;
                free.insert((path, out))
            }
        };
        let row = NodeRow::of(node)?;
        let cells = [
            Some(row.id.as_str()),
            Some(&row.label),
            Some(&row.name),
            row.parent.as_deref(),
            Some(&row.metrics),
            row.props.as_deref(),
            row.source.as_deref(),
            Some(&row.traits),
        ];
        refuse(&cells)?;
        csv::row(out, &cells, ABSENT)?;
    }
    let mut by_group: BTreeMap<(Ident, Ident, Ident), (PathBuf, BufWriter<File>)> = BTreeMap::new();
    for edge in &graph.edges {
        let end = |id: &str| {
            label_of
                .get(id)
                .map(|label| (*label).clone())
                .ok_or_else(|| Error::Dangling(id.to_owned()))
        };
        let kind = names
            .edge(&edge.label)
            .ok_or_else(|| Error::Dangling(edge.label.clone()))?
            .clone();
        let key = (kind, end(&edge.from)?, end(&edge.to)?);
        let (_, out) = match by_group.entry(key) {
            Entry::Occupied(held) => held.into_mut(),
            Entry::Vacant(free) => {
                let (kind, from, to) = free.key();
                let path = dir.join(format!("edges-{kind}-{from}-{to}.csv"));
                let out = create(&path, EDGE_HEADER)?;
                free.insert((path, out))
            }
        };
        let row = EdgeRow::of(edge)?;
        let weight = row.weight.to_string();
        let cells = [
            Some(row.from.as_str()),
            Some(row.to.as_str()),
            Some(row.label.as_str()),
            Some(weight.as_str()),
            row.props.as_deref(),
        ];
        refuse(&cells)?;
        csv::row(out, &cells, ABSENT)?;
    }
    by_label.values_mut().try_for_each(|(_, out)| out.flush())?;
    by_group.values_mut().try_for_each(|(_, out)| out.flush())?;
    Ok(Staged {
        nodes: by_label.into_iter().map(|(label, (path, _))| (label, path)).collect(),
        edges: by_group
            .into_iter()
            .map(|((kind, from, to), (path, _))| EdgeFile { kind, from, to, path })
            .collect(),
    })
}
