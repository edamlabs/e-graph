//! Neo4j statements: schema, load, read back, GDS projection and algorithm calls.
//!
//! Where Cypher and GQL differ the text carries a marker, `{each}`, `{create}` or `{and}`, that the dialect fills.

use egraph_naming::Ident;

use crate::bank::typed::{Slot, bind};
use crate::model::Dialect;

/// One Neo4j statement, by what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo4jStatement {
    Version,
    GdsVersion,
    Constraint,
    ConstraintScope,
    ClearScopeEdges,
    ClearScopeNodes,
    LoadNodesTyped,
    LoadEdgesTyped,
    ProjectAll,
    BfsTyped,
    SsspTyped,
    PathTyped,
    ClearEdges,
    ClearNodes,
    LoadNodes,
    LoadEdges,
    ReadNodes,
    ReadEdges,
    Project,
    Drop,
    Wcc,
    Scc,
    Bfs,
    Sssp,
    Pagerank,
    Cdlp,
    Louvain,
    Layers,
    Lcc,
}

/// Relationship orientations of a GDS projection.
pub const NATURAL: &str = "NATURAL";
pub const UNDIRECTED: &str = "UNDIRECTED";

const GQL_PREFIX: &str = "CYPHER 25 ";

impl Neo4jStatement {
    #[allow(clippy::too_many_lines, reason = "a statement bank is one match over its statements")]
    const fn body(self) -> &'static str {
        match self {
            Self::Version => {
                "CALL dbms.components() YIELD name, versions WHERE name = 'Neo4j Kernel' RETURN versions[0] AS version"
            }
            Self::GdsVersion => "RETURN gds.version() AS version",
            Self::Constraint => "CREATE CONSTRAINT node_id IF NOT EXISTS FOR (n:Node) REQUIRE n.id IS UNIQUE",
            // ### One constraint for every label: an id is unique within its scope, never across scopes or against the user's nodes.
            Self::ConstraintScope => {
                "CREATE CONSTRAINT egraph_scope_id IF NOT EXISTS FOR (n:EGraph) REQUIRE (n.scope, n.id) IS UNIQUE"
            }
            // ### Edges first, between the scope's own nodes only; the nodes then go with whatever the user hung on them.
            Self::ClearScopeEdges => {
                "MATCH (a:EGraph {scope: $scope})-[e]->(b:EGraph {scope: $scope}) \
                 CALL (e) { DELETE e } IN TRANSACTIONS OF 50000 ROWS"
            }
            Self::ClearScopeNodes => {
                "MATCH (n:EGraph {scope: $scope}) CALL (n) { DETACH DELETE n } IN TRANSACTIONS OF 50000 ROWS"
            }
            Self::LoadNodesTyped => {
                "{each} {create} (:EGraph{and}{label} {scope: $scope, id: r.id, label: r.label, name: r.name, parent: r.parent, \
                 metrics: r.metrics, props: r.props, source: r.source, traits: r.traits})"
            }
            Self::LoadEdgesTyped => {
                "{each} MATCH (a:EGraph:{from} {scope: $scope, id: r.from}), (b:EGraph:{to} {scope: $scope, id: r.to}) \
                 {create} (a)-[:{type} {label: r.label, weight: r.weight, props: r.props}]->(b)"
            }
            // ### Every label and every type, weights kept: the engine's own '*' projection.
            Self::ProjectAll => {
                "CALL gds.graph.project($graph, 'EGraph', {ALL: {type: '*', orientation: $orientation, \
                 properties: ['weight']}}) YIELD nodeCount RETURN nodeCount"
            }
            Self::BfsTyped => {
                "MATCH (s:EGraph {scope: $scope, id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, {sourceNode: s, concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, toInteger(totalCost) AS value"
            }
            Self::SsspTyped => {
                "MATCH (s:EGraph {scope: $scope, id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, \
                 {sourceNode: s, relationshipWeightProperty: 'weight', concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, totalCost AS value"
            }
            // ### The shortest path by hops between two ids; the predicate keeps it inside the scope, as the pattern says it.
            Self::PathTyped => {
                "MATCH (a:EGraph {scope: $scope, id: $from}), (b:EGraph {scope: $scope, id: $to}) \
                 {shortest} WHERE all(n IN nodes(p) WHERE n.scope = $scope) RETURN [n IN nodes(p) | n.id] AS ids"
            }
            // ### Edges first: a batch of hub nodes under DETACH DELETE drags millions of edges into one transaction.
            Self::ClearEdges => "MATCH ()-[e:EDGE]->() CALL (e) { DELETE e } IN TRANSACTIONS OF 50000 ROWS",
            Self::ClearNodes => "MATCH (n:Node) CALL (n) { DELETE n } IN TRANSACTIONS OF 50000 ROWS",
            Self::LoadNodes => {
                "{each} {create} (:Node {id: r.id, label: r.label, name: r.name, parent: r.parent, \
                 metrics: r.metrics, props: r.props, source: r.source, traits: r.traits})"
            }
            Self::LoadEdges => {
                "{each} MATCH (a:Node {id: r.from}), (b:Node {id: r.to}) \
                 {create} (a)-[:EDGE {label: r.label, weight: r.weight, props: r.props}]->(b)"
            }
            Self::ReadNodes => {
                "MATCH (n:Node) RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdges => {
                "MATCH (a:Node)-[e:EDGE]->(b:Node) \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::Project => {
                "CALL gds.graph.project($graph, 'Node', {EDGE: {orientation: $orientation, properties: ['weight']}}) \
                 YIELD nodeCount RETURN nodeCount"
            }
            Self::Drop => "CALL gds.graph.drop($graph, false) YIELD graphName RETURN graphName",
            Self::Wcc => {
                "CALL gds.wcc.stream($graph, {concurrency: $threads}) YIELD nodeId, componentId \
                 RETURN gds.util.asNode(nodeId).id AS id, componentId AS value"
            }
            Self::Scc => {
                "CALL gds.scc.stream($graph, {concurrency: $threads}) YIELD nodeId, componentId \
                 RETURN gds.util.asNode(nodeId).id AS id, componentId AS value"
            }
            // ### gds.bfs.stream returns the visit order, not depths: the unweighted single-source shortest path is the depth.
            Self::Bfs => {
                "MATCH (s:Node {id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, {sourceNode: s, concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, toInteger(totalCost) AS value"
            }
            Self::Sssp => {
                "MATCH (s:Node {id: $source}) \
                 CALL gds.allShortestPaths.dijkstra.stream($graph, \
                 {sourceNode: s, relationshipWeightProperty: 'weight', concurrency: $threads}) \
                 YIELD targetNode, totalCost RETURN gds.util.asNode(targetNode).id AS id, totalCost AS value"
            }
            Self::Pagerank => {
                "CALL gds.pageRank.stream($graph, {maxIterations: $iterations, dampingFactor: $damping, \
                 tolerance: 0.0, concurrency: $threads}) YIELD nodeId, score \
                 RETURN gds.util.asNode(nodeId).id AS id, score AS value"
            }
            Self::Cdlp => {
                "CALL gds.labelPropagation.stream($graph, {maxIterations: $iterations, concurrency: $threads}) \
                 YIELD nodeId, communityId RETURN gds.util.asNode(nodeId).id AS id, communityId AS value"
            }
            Self::Louvain => {
                "CALL gds.louvain.stream($graph, {concurrency: $threads}) YIELD nodeId, communityId \
                 RETURN gds.util.asNode(nodeId).id AS id, communityId AS value"
            }
            // ### Longest path from any source of a DAG: the layer index of each vertex.
            Self::Layers => {
                "CALL gds.dag.longestPath.stream($graph, {concurrency: $threads}) YIELD targetNode, totalCost \
                 RETURN gds.util.asNode(targetNode).id AS id, toInteger(max(totalCost)) AS value"
            }
            Self::Lcc => {
                "CALL gds.localClusteringCoefficient.stream($graph, {concurrency: $threads}) \
                 YIELD nodeId, localClusteringCoefficient \
                 RETURN gds.util.asNode(nodeId).id AS id, localClusteringCoefficient AS value"
            }
        }
    }

    /// The statement as the dialect writes it.
    #[must_use]
    pub fn text(self, dialect: Dialect) -> String {
        let (each, create, and, shortest, prefix) = match dialect {
            Dialect::Cypher => (
                "UNWIND $rows AS r",
                "CREATE",
                ":",
                "MATCH p = shortestPath((a)-[*]->(b))",
                "",
            ),
            Dialect::Gql => (
                "FOR r IN $rows",
                "INSERT",
                "&",
                "MATCH p = ANY SHORTEST (a)-[]->+(b)",
                GQL_PREFIX,
            ),
        };
        format!(
            "{prefix}{}",
            self.body()
                .replace("{each}", each)
                .replace("{create}", create)
                .replace("{and}", and)
                .replace("{shortest}", shortest)
        )
    }

    /// The statement as the dialect writes it, its slots bound to the identifiers of a mapping.
    #[must_use]
    pub fn bound(self, dialect: Dialect, slots: &[(Slot, &Ident)]) -> String {
        bind(&self.text(dialect), slots)
    }
}
