//! A dataset in Graphalytics layout — `<name>.v`, `<name>.e`, `<name>.properties` — as a `graph/0.1` document.

use std::fs;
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
    let vertices = file("v")?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    let edges = file("e")?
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
    Ok(Dataset {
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
        let nodes = self
            .vertices
            .iter()
            .map(|id| build::node(id, VERTEX_LABEL, id, None))
            .collect();
        let edges = self
            .edges
            .iter()
            .map(|(from, to, weight)| Edge {
                from: from.clone(),
                to: to.clone(),
                label: EDGE_LABEL.to_owned(),
                weight: *weight,
                props: None,
            })
            .collect();
        build::graph(Some("graphalytics".to_owned()), Some(self.name.clone()), nodes, edges)
    }
}
