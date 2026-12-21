//! Memgraph statements: schema, load, read back and MAGE calls.

use std::path::Path;

use egraph_naming::Ident;

use crate::bank::typed::{Slot, bind};

/// What an absent value is written as in the files `LOAD CSV` reads, and what `NULLIF` is told reads as null.
pub const ABSENT: &str = "\\N";

/// One Memgraph statement, by what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemgraphStatement {
    Version,
    DropIndex,
    CreateIndex,
    DropIndexTyped,
    CreateIndexTyped,
    ConstraintScope,
    ClearScopeEdges,
    ClearScopeNodes,
    LoadNodesTyped,
    LoadEdgesTyped,
    StorageAnalytical,
    StorageTransactional,
    LoadNodesCsv,
    LoadEdgesCsv,
    BfsTyped,
    SsspTyped,
    PathTyped,
    Clear,
    LoadNodes,
    LoadEdges,
    ReadNodes,
    ReadEdges,
    Wcc,
    Scc,
    Bfs,
    Sssp,
    Pagerank,
    Louvain,
    Lcc,
}

impl MemgraphStatement {
    /// The statement text.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Version => "SHOW VERSION",
            Self::DropIndex => "DROP INDEX ON :Node(id)",
            Self::CreateIndex => "CREATE INDEX ON :Node(id)",
            Self::DropIndexTyped => "DROP INDEX ON :EGraph(id)",
            Self::CreateIndexTyped => "CREATE INDEX ON :EGraph(id)",
            // ### An id is unique within its scope, never across scopes or against the user's nodes.
            Self::ConstraintScope => "CREATE CONSTRAINT ON (n:EGraph) ASSERT n.scope, n.id IS UNIQUE",
            Self::ClearScopeEdges => "MATCH (a:EGraph {scope: $scope})-[e]->(b:EGraph {scope: $scope}) DELETE e",
            Self::ClearScopeNodes => "MATCH (n:EGraph {scope: $scope}) DETACH DELETE n",
            Self::LoadNodesTyped => {
                "UNWIND $rows AS r CREATE (:EGraph:{label} {scope: $scope, id: r.id, label: r.label, name: r.name, parent: r.parent, \
                 metrics: r.metrics, props: r.props, source: r.source, traits: r.traits})"
            }
            Self::LoadEdgesTyped => {
                "UNWIND $rows AS r MATCH (a:EGraph:{from} {scope: $scope, id: r.from}), (b:EGraph:{to} {scope: $scope, id: r.to}) \
                 CREATE (a)-[:{type} {label: r.label, weight: r.weight, props: r.props}]->(b)"
            }
            // ### Analytical storage keeps no deltas: the import it is documented for, switched back before the constraint.
            Self::StorageAnalytical => "STORAGE MODE IN_MEMORY_ANALYTICAL",
            Self::StorageTransactional => "STORAGE MODE IN_MEMORY_TRANSACTIONAL",
            // ### LOAD CSV reads text: absent values are the marker, the weight a number again.
            Self::LoadNodesCsv => {
                "LOAD CSV FROM '{path}' WITH HEADER NULLIF '{absent}' AS r \
                 CREATE (:EGraph:{label} {scope: $scope, id: r.id, label: r.label, name: r.name, parent: r.parent, \
                 metrics: r.metrics, props: r.props, source: r.source, traits: r.traits})"
            }
            Self::LoadEdgesCsv => {
                "LOAD CSV FROM '{path}' WITH HEADER NULLIF '{absent}' AS r \
                 MATCH (a:EGraph:{from} {scope: $scope, id: r.from}), (b:EGraph:{to} {scope: $scope, id: r.to}) \
                 CREATE (a)-[:{type} {label: r.label, weight: toFloat(r.weight), props: r.props}]->(b)"
            }
            Self::BfsTyped => {
                "MATCH p = (s:EGraph {scope: $scope, id: $source})-[*BFS]->(t) RETURN t.id AS id, size(p) AS value"
            }
            Self::SsspTyped => {
                "MATCH (s:EGraph {scope: $scope, id: $source})-[r *WSHORTEST (r, n | r.weight) total]->(t) \
                 RETURN t.id AS id, total AS value"
            }
            // ### Breadth-first from the source, kept in the scope by its filter, then the one target.
            Self::PathTyped => {
                "MATCH p = (a:EGraph {scope: $scope, id: $from})-[*BFS (r, n | n.scope = $scope)]->(b:EGraph {scope: $scope, id: $to}) \
                 RETURN [n IN nodes(p) | n.id] AS ids LIMIT 1"
            }
            Self::Clear => "MATCH (n) DETACH DELETE n",
            Self::LoadNodes => {
                "UNWIND $rows AS r CREATE (:Node {id: r.id, label: r.label, name: r.name, parent: r.parent, \
                 metrics: r.metrics, props: r.props, source: r.source, traits: r.traits})"
            }
            Self::LoadEdges => {
                "UNWIND $rows AS r MATCH (a:Node {id: r.from}), (b:Node {id: r.to}) \
                 CREATE (a)-[:EDGE {label: r.label, weight: r.weight, props: r.props}]->(b)"
            }
            Self::ReadNodes => {
                "MATCH (n:Node) RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdges => {
                "MATCH (a:Node)-[e:EDGE]->(b:Node) \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::Wcc => {
                "CALL weakly_connected_components.get() YIELD node, component_id \
                 RETURN node.id AS id, component_id AS value"
            }
            // ### MAGE has no native SCC: the NetworkX-backed module returns the components as lists of nodes.
            Self::Scc => {
                "CALL nxalg.strongly_connected_components() YIELD components \
                 UNWIND range(0, size(components) - 1) AS component \
                 UNWIND components[component] AS member RETURN member.id AS id, component AS value"
            }
            // ### The BFS expansion excludes its source: the driver adds it at depth 0.
            Self::Bfs => "MATCH p = (s:Node {id: $source})-[*BFS]->(t:Node) RETURN t.id AS id, size(p) AS value",
            Self::Sssp => {
                "MATCH (s:Node {id: $source})-[r:EDGE *WSHORTEST (r, n | r.weight) total]->(t:Node) \
                 RETURN t.id AS id, total AS value"
            }
            Self::Pagerank => {
                "CALL pagerank.get($iterations, $damping, 0.0, $threads) YIELD node, rank \
                 RETURN node.id AS id, rank AS value"
            }
            Self::Louvain => {
                "CALL community_detection.get('weight', false, 100000, 0.000001, 0.01, $threads) \
                 YIELD node, community_id RETURN node.id AS id, community_id AS value"
            }
            Self::Lcc => "CALL nxalg.clustering() YIELD node, clustering RETURN node.id AS id, clustering AS value",
        }
    }

    /// A file-reading statement with its file's `path` and its slots bound.
    #[must_use]
    pub fn from_file(self, slots: &[(Slot, &Ident)], path: &Path) -> String {
        let quoted = |text: &str| text.replace('\\', "\\\\").replace('\'', "\\'");
        bind(
            &self
                .text()
                .replace("{path}", &quoted(&path.to_string_lossy()))
                .replace("{absent}", &quoted(ABSENT)),
            slots,
        )
    }

    /// The statement text, its slots bound to the identifiers of a mapping.
    #[must_use]
    pub fn bound(self, slots: &[(Slot, &Ident)]) -> String {
        bind(self.text(), slots)
    }
}
