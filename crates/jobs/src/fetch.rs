//! One content job's run: the content of the nodes a job is about, read from the files under its root.

use egraph_content::bank::FILE;
use egraph_content::file::FilePort;
use egraph_content::resolver::Resolver;
use egraph_core::model::annotation::Depth;
use egraph_core::model::graph::Graph;
use serde_json::{Value, json};

use crate::slice::Slice;
use crate::state::Spec;
use crate::store::Error;

/// Reads the content of a job's nodes.
pub struct Fetch;

impl Fetch {
    /// What `/content` answers for the node of `spec` and its depth, `{node, content}`, read from `spec.root`.
    ///
    /// # Errors
    /// A spec with no node or no root, a node the graph does not hold, a root that cannot be read.
    pub fn run(graph: &Graph, spec: &Spec) -> Result<Value, Error> {
        let node = spec
            .node
            .as_deref()
            .ok_or_else(|| Error::Engine("a content job names a node".to_owned()))?;
        let root = spec
            .root
            .as_deref()
            .ok_or_else(|| Error::Engine("a content job names no root to read the files from".to_owned()))?;
        let slice = Slice::cut(graph, node, spec.depth.unwrap_or(Depth::Node))?;
        let port = FilePort::rooted(root).map_err(|e| Error::Io(root.to_owned(), e))?;
        let reached: Vec<_> = slice.nodes.iter().collect();
        let content = Resolver::new().with(FILE, port).resolve_nodes(graph, &reached);
        Ok(json!({ "node": node, "content": content }))
    }
}
