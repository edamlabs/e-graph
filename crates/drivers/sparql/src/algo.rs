//! What SPARQL can say about a graph's shape: breadth-first depth, asked level by level.
//!
//! SPARQL 1.1 property paths (`eg:link+`, `eg:link*`) answer reachability, not distance: they return the set, never
//! the length of the shortest path. The honest equivalent of BFS is therefore client-driven: each level is one SELECT
//! over the frontier (`Statement::Step`), the engine is the neighbour oracle. `Statement::Reach` is the property-path
//! form and the cross-check of which vertices a depth may exist for. Every other bench algorithm has no SPARQL form.

use std::collections::HashMap;

use crate::bank::{self, Statement, UNREACHED};
use crate::error::Result;
use crate::store::Triplestore;

/// The frontier ids sent per statement.
const CHUNK: usize = 5_000;

fn values(ids: &[&str]) -> String {
    ids.iter()
        .map(|id| format!("<{}>", bank::node_iri(id)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The depth of every vertex from `source` in the graph `dataset` (a scope's named graph, or the store's default):
/// `UNREACHED` when the search never gets there.
///
/// # Errors
/// The store failed a statement.
pub fn bfs(
    store: &dyn Triplestore,
    dataset: Option<&str>,
    source: &str,
    directed: bool,
    vertices: &[String],
) -> Result<HashMap<String, i64>> {
    let step = if directed {
        Statement::Step
    } else {
        Statement::StepUndirected
    };
    let mut depth: HashMap<String, i64> = HashMap::from([(source.to_owned(), 0)]);
    let mut frontier = vec![source.to_owned()];
    let mut level = 0;
    while !frontier.is_empty() {
        level += 1;
        let mut next = Vec::new();
        for chunk in frontier.chunks(CHUNK) {
            let ids: Vec<&str> = chunk.iter().map(String::as_str).collect();
            for row in store.select(&step.render_in(&values(&ids), dataset))? {
                if let Some(id) = row.get("id").filter(|id| !depth.contains_key(*id)) {
                    depth.insert(id.clone(), level);
                    next.push(id.clone());
                }
            }
        }
        frontier = next;
    }
    Ok(vertices
        .iter()
        .map(|v| (v.clone(), depth.get(v).copied().unwrap_or(UNREACHED)))
        .collect())
}

/// The vertices reachable from `source` by any number of edges, source included: one property-path query.
///
/// # Errors
/// The store failed the statement.
pub fn reach(store: &dyn Triplestore, dataset: Option<&str>, source: &str) -> Result<Vec<String>> {
    let mut ids: Vec<String> = store
        .select(&Statement::Reach.render_in(&format!("<{}>", bank::node_iri(source)), dataset))?
        .into_iter()
        .filter_map(|mut row| row.remove("id"))
        .collect();
    ids.sort();
    Ok(ids)
}
