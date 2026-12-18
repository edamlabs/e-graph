//! A dataset in Graphalytics layout — `<name>.v`, `<name>.e`, `<name>.properties` — as a `graph/0.1` document.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use egraph_core::model::graph::{Edge, Graph};

use crate::bank::{EDGE_LABEL, VERTEX_LABEL};
use crate::build;
use crate::error::{Error, Result};

/// What the three files say.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub name: String,
    pub directed: bool,
    /// The vertex a BFS or SSSP starts from, when the properties name one.
    pub source: Option<String>,
    pub vertices: Vec<String>,
    pub edges: Vec<(String, String, f64)>,
    /// The label of each vertex, one per line of `.v`, when the dataset has a `.vlabel` sidecar.
    pub labels: Option<Vec<String>>,
    /// The type of each edge, one per line of `.e`, when the dataset has an `.etype` sidecar.
    pub kinds: Option<Vec<String>>,
    /// The source's own key of the vertices that have one (`.ids`), by vertex id: the node's name.
    pub keys: HashMap<String, String>,
}

fn property<'a>(properties: &'a str, name: &str, key: &str) -> Option<&'a str> {
    let wanted = format!("graph.{name}.{key}");
    properties
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .find_map(|line| {
            line.split_once('=')
                .filter(|(k, _)| k.trim() == wanted)
                .map(|(_, v)| v.trim())
        })
}

/// Read the dataset in `dir`; its name is the directory's.
///
/// # Errors
/// A file is missing or a line does not parse.
pub fn read(dir: &Path) -> Result<Dataset> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::Dataset(format!("{} has no name", dir.display())))?
        .to_owned();
    let file = |ext: &str| fs::read_to_string(dir.join(format!("{name}.{ext}"))).map_err(Error::from);
    let properties = file("properties")?;
    let vertices: Vec<String> = file("v")?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    let edges: Vec<(String, String, f64)> = file("e")?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut parts = line.split_whitespace();
            let (Some(from), Some(to)) = (parts.next(), parts.next()) else {
                return Err(Error::Dataset(format!("edge line `{line}`")));
            };
            let weight = parts
                .next()
                .map_or(Ok(1.0), str::parse)
                .map_err(|_| Error::Dataset(format!("weight in `{line}`")))?;
            Ok((from.to_owned(), to.to_owned(), weight))
        })
        .collect::<Result<_>>()?;
    let sidecar = |ext: &str| match file(ext) {
        Ok(text) => Ok(Some(text)),
        Err(Error::Io(error)) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    let lines = |text: Option<String>| text.map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>());
    let labels = lines(sidecar("vlabel")?)
        .map(|rows| {
            rows.iter()
                .zip(&vertices)
                .map(|(row, id)| {
                    row.split_once('\t')
                        .filter(|(at, _)| at == id)
                        .map(|(_, label)| label.to_owned())
                        .ok_or_else(|| Error::Dataset(format!("`.vlabel` does not follow `.v` at vertex {id}")))
                })
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let kinds = lines(sidecar("etype")?);
    let keys = lines(sidecar("ids")?)
        .into_iter()
        .flatten()
        .filter_map(|row| row.split_once('\t').map(|(id, key)| (id.to_owned(), key.to_owned())))
        .collect();
    let follows = |sidecar: Option<usize>, count: usize| sidecar.is_none_or(|lines| lines == count);
    follows(labels.as_ref().map(Vec::len), vertices.len())
        .then_some(())
        .ok_or_else(|| Error::Dataset("`.vlabel` has another number of lines than `.v`".to_owned()))?;
    follows(kinds.as_ref().map(Vec::len), edges.len())
        .then_some(())
        .ok_or_else(|| Error::Dataset("`.etype` has another number of lines than `.e`".to_owned()))?;
    Ok(Dataset {
        labels,
        kinds,
        keys,
        directed: property(&properties, &name, "directed").is_none_or(|v| v == "true"),
        source: property(&properties, &name, "bfs.source-vertex").map(str::to_owned),
        name,
        vertices,
        edges,
    })
}

impl Dataset {
    /// The dataset as a graph: a `Vertex` node per vertex, an `edge` edge per line.
    #[must_use]
    pub fn graph(&self) -> Graph {
        let label = |at: usize| {
            self.labels
                .as_ref()
                .and_then(|labels| labels.get(at))
                .map_or(VERTEX_LABEL, String::as_str)
        };
        let kind = |at: usize| {
            self.kinds
                .as_ref()
                .and_then(|kinds| kinds.get(at))
                .map_or(EDGE_LABEL, String::as_str)
        };
        let nodes = self
            .vertices
            .iter()
            .enumerate()
            .map(|(at, id)| build::node(id, label(at), self.keys.get(id).map_or(id, String::as_str), None))
            .collect();
        let edges = self
            .edges
            .iter()
            .enumerate()
            .map(|(at, (from, to, weight))| Edge {
                from: from.clone(),
                to: to.clone(),
                label: kind(at).to_owned(),
                weight: *weight,
                props: None,
            })
            .collect();
        build::graph(Some("graphalytics".to_owned()), Some(self.name.clone()), nodes, edges)
    }
}
