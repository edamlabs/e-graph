//! A Graphalytics dataset (`<name>.v`, `<name>.e`, `<name>.properties`) as a `graph/0.1` document.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use egraph_core::model::annotation::{Annotations, Values};
use egraph_core::model::graph::{Edge, Graph, Node, SCHEMA};

use crate::error::{Error, Result};
use crate::model::{Algorithm, Params};

const VERTEX_LABEL: &str = "Vertex";
const EDGE_LABEL: &str = "EDGE";

mod key {
    pub const DIRECTED: &str = ".directed";
    pub const BFS_SOURCE: &str = ".bfs.source-vertex";
    pub const SSSP_SOURCE: &str = ".sssp.source-vertex";
    pub const DAMPING: &str = ".pr.damping-factor";
    pub const PAGERANK_ITERATIONS: &str = ".pr.num-iterations";
    pub const CDLP_ITERATIONS: &str = ".cdlp.max-iterations";
}

/// A dataset read from disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub name: String,
    pub graph: Graph,
    pub directed: bool,
    properties: Vec<(String, String)>,
}

impl Dataset {
    /// Reads the dataset in a directory; its name is the directory's.
    ///
    /// # Errors
    /// A file is missing, or a line is not what Graphalytics writes.
    pub fn read(dir: &Path) -> Result<Self> {
        let name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::Dataset(format!("{} has no name", dir.display())))?
            .to_owned();
        let file = |extension: &str| fs::read_to_string(dir.join(format!("{name}.{extension}")));
        let properties: Vec<(String, String)> = file("properties")?
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
            .collect();
        let nodes = file("v")?
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .map(|id| Node {
                id: id.to_owned(),
                label: VERTEX_LABEL.to_owned(),
                name: id.to_owned(),
                parent: None,
                metrics: BTreeMap::default(),
                props: None,
                source: None,
                traits: Values::default(),
            })
            .collect();
        let edges = file("e")?
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(Self::edge)
            .collect::<Result<_>>()?;
        let graph = Graph {
            schema: SCHEMA.to_owned(),
            domain: None,
            title: Some(name.clone()),
            nodes,
            edges,
            signals: Vec::new(),
            intrinsics: None,
            namespaces: Vec::new(),
            annotations: Annotations::default(),
            annotation_errors: Vec::new(),
        };
        let mut dataset = Self {
            name,
            graph,
            directed: true,
            properties,
        };
        dataset.directed = dataset.property(key::DIRECTED).is_none_or(|value| value == "true");
        Ok(dataset)
    }

    fn edge(line: &str) -> Result<Edge> {
        let mut fields = line.split_whitespace();
        let (Some(from), Some(to)) = (fields.next(), fields.next()) else {
            return Err(Error::Dataset(format!("edge line `{line}`")));
        };
        let weight = fields
            .next()
            .map(|text| {
                text.parse::<f64>()
                    .map_err(|_| Error::Dataset(format!("edge weight in `{line}`")))
            })
            .transpose()?
            .unwrap_or(1.0);
        Ok(Edge {
            from: from.to_owned(),
            to: to.to_owned(),
            label: EDGE_LABEL.to_owned(),
            weight,
            props: None,
        })
    }

    fn property(&self, suffix: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(key, _)| key.ends_with(suffix))
            .map(|(_, value)| value.as_str())
    }

    /// The parameters the dataset's properties give an algorithm.
    #[must_use]
    pub fn params(&self, algorithm: Algorithm, threads: usize) -> Params {
        let defaults = Params::default();
        let source = match algorithm {
            Algorithm::Bfs => self.property(key::BFS_SOURCE),
            Algorithm::Sssp => self.property(key::SSSP_SOURCE),
            _ => None,
        };
        let iterations = match algorithm {
            Algorithm::Pagerank => self.property(key::PAGERANK_ITERATIONS),
            Algorithm::Cdlp => self.property(key::CDLP_ITERATIONS),
            _ => None,
        };
        Params {
            source: source.map(str::to_owned),
            damping: self
                .property(key::DAMPING)
                .and_then(|text| text.parse().ok())
                .unwrap_or(defaults.damping),
            iterations: iterations
                .and_then(|text| text.parse().ok())
                .unwrap_or(defaults.iterations),
            threads,
            undirected: !self.directed,
        }
    }

    /// The graph with every edge also running backwards: what an engine without an undirected mode needs to
    /// read an undirected dataset.
    #[must_use]
    pub fn mirrored(&self) -> Graph {
        let mut graph = self.graph.clone();
        let backwards: Vec<Edge> = graph
            .edges
            .iter()
            .map(|edge| Edge {
                from: edge.to.clone(),
                to: edge.from.clone(),
                ..edge.clone()
            })
            .collect();
        graph.edges.extend(backwards);
        graph
    }
}
