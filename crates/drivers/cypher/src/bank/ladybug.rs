//! Ladybug statements: schema-first DDL, bulk `COPY`, read back and the recursive-relationship traversals.

use egraph_naming::{Ident, Scope};

use crate::bank::typed::{Slot, bind};

/// One Ladybug statement, by what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadybugStatement {
    Version,
    Count,
    MaxDepth,
    NodeTable,
    EdgeTable,
    CopyNodes,
    CopyEdges,
    NodeTableTyped,
    RelGroupTyped,
    MarkerTable,
    ShowGroup,
    AddPair,
    ClearScopeEdges,
    ClearScopeNodes,
    RegisterScope,
    ReadNodesScoped,
    ReadEdgesScoped,
    LinkedScoped,
    CountScoped,
    CountLabel,
    CountType,
    CopyNodesTyped,
    CopyEdgesTyped,
    BfsTyped,
    SsspTyped,
    Tables,
    NodesOfScoped,
    EdgesAmongScoped,
    HopOutScoped,
    HopInScoped,
    HopBothScoped,
    LinkedNamedScoped,
    PathTyped,
    ReadNodes,
    ReadEdges,
    Bfs,
    Sssp,
}

/// The `COPY` options: no header, a doubled quote escapes a quote.
const COPY_OPTIONS: &str = "HEADER=false, ESCAPE='\"'";
/// Quoted values may hold line breaks only when the reader is serial.
const COPY_SERIAL: &str = ", PARALLEL=false";

impl LadybugStatement {
    const fn body(self) -> &'static str {
        match self {
            Self::Version => "CALL db_version() RETURN *",
            Self::MaxDepth => "CALL var_length_extend_max_depth = {depth}",
            Self::Count => "MATCH (n:Node) RETURN count(n)",
            Self::NodeTable => {
                "CREATE NODE TABLE Node(id STRING, label STRING, name STRING, parent STRING, metrics STRING, \
                 props STRING, source STRING, traits STRING, PRIMARY KEY (id))"
            }
            Self::EdgeTable => "CREATE REL TABLE EDGE(FROM Node TO Node, label STRING, weight DOUBLE, props STRING)",
            Self::CopyNodes => "COPY Node FROM '{path}'",
            Self::CopyEdges => "COPY EDGE FROM '{path}'",
            // ### A table is shared by every scope that uses its label, so the key is `scope:id`: an id alone may repeat.
            Self::NodeTableTyped => {
                "CREATE NODE TABLE IF NOT EXISTS {label}(key STRING, scope STRING, id STRING, label STRING, \
                 name STRING, parent STRING, metrics STRING, props STRING, source STRING, traits STRING, \
                 PRIMARY KEY (key))"
            }
            // ### One group per type: a table per pair of labels, all answering to the type's own name.
            Self::RelGroupTyped => {
                "CREATE REL TABLE GROUP IF NOT EXISTS {type} ({pairs}, label STRING, weight DOUBLE, props STRING)"
            }
            // ### The marker: a node table holding one row per scope, so a scope's property exists to be matched.
            Self::MarkerTable => "CREATE NODE TABLE IF NOT EXISTS EGraph(key STRING, scope STRING, PRIMARY KEY (key))",
            Self::ShowGroup => "CALL show_connection('{type_bare}') RETURN *",
            Self::AddPair => "ALTER TABLE {type} ADD FROM {from} TO {to}",
            Self::ClearScopeEdges => "MATCH (a)-[e]->(b) WHERE a.scope = $scope AND b.scope = $scope DELETE e",
            Self::ClearScopeNodes => "MATCH (n) WHERE n.scope = $scope DETACH DELETE n",
            Self::RegisterScope => "CREATE (:EGraph {key: $scope, scope: $scope})",
            Self::CountLabel => "MATCH (n:{label}) WHERE n.scope = $scope RETURN count(n)",
            Self::CountType => "MATCH (a)-[e:{type}]->(b) WHERE a.scope = $scope AND b.scope = $scope RETURN count(e)",
            Self::CountScoped => "MATCH (n) WHERE n.scope = $scope AND label(n) <> 'EGraph' RETURN count(n)",
            Self::ReadNodesScoped => {
                "MATCH (n) WHERE n.scope = $scope AND label(n) <> 'EGraph' \
                 RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdgesScoped => {
                "MATCH (a)-[e]->(b) WHERE a.scope = $scope AND b.scope = $scope \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::LinkedScoped => {
                "MATCH (a:{from})-[:{type}]->(b:{to}) WHERE a.scope = $scope AND b.scope = $scope \
                 RETURN a.id AS from, b.id AS to"
            }
            Self::CopyNodesTyped => "COPY {label} FROM '{path}'",
            Self::CopyEdgesTyped => "COPY {type} FROM '{path}'",
            Self::BfsTyped => {
                "MATCH (s {scope: $scope, id: $source})-[e* SHORTEST 1..{depth}]->(t) RETURN t.id AS id, length(e) AS value"
            }
            Self::SsspTyped => {
                "MATCH (s {scope: $scope, id: $source})-[e* WSHORTEST(weight) 1..{depth}]->(t) RETURN t.id AS id, cost(e) AS value"
            }
            Self::Tables => "CALL show_tables() RETURN name",
            // ### The key is `scope:id`, the primary key: a lookup by key, never a scan for the id.
            Self::NodesOfScoped => {
                "MATCH (n) WHERE n.key IN $keys AND label(n) <> 'EGraph' \
                 RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::EdgesAmongScoped => {
                "MATCH (a)-[e]->(b) WHERE a.key IN $keys AND b.key IN $keys \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::HopOutScoped => {
                "MATCH (a)-[e{rel}]->(b) WHERE a.key IN $keys AND b.scope = $scope RETURN DISTINCT a.id AS from, b.id AS to"
            }
            Self::HopInScoped => {
                "MATCH (a)<-[e{rel}]-(b) WHERE a.key IN $keys AND b.scope = $scope RETURN DISTINCT a.id AS from, b.id AS to"
            }
            Self::HopBothScoped => {
                "MATCH (a)-[e{rel}]-(b) WHERE a.key IN $keys AND b.scope = $scope RETURN DISTINCT a.id AS from, b.id AS to"
            }
            Self::LinkedNamedScoped => {
                "MATCH (a:{from})-[:{type}]->(b:{to}) WHERE a.scope = $scope AND b.scope = $scope AND b.name = $name \
                 RETURN a.id AS from, b.id AS to"
            }
            Self::PathTyped => {
                "MATCH p = (a {key: $from})-[* SHORTEST 1..{depth}]->(b {key: $to}) \
                 RETURN properties(nodes(p), 'id') AS ids LIMIT 1"
            }
            Self::ReadNodes => {
                "MATCH (n:Node) RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdges => {
                "MATCH (a:Node)-[e:EDGE]->(b:Node) \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::Bfs => {
                "MATCH (s:Node {id: $source})-[e:EDGE* SHORTEST 1..{depth}]->(t:Node) \
                 RETURN t.id AS id, length(e) AS value"
            }
            Self::Sssp => {
                "MATCH (s:Node {id: $source})-[e:EDGE* WSHORTEST(weight) 1..{depth}]->(t:Node) \
                 RETURN t.id AS id, cost(e) AS value"
            }
        }
    }

    /// The statement with its file `path` and traversal `depth` bound; `serial` reads quoted line breaks.
    #[must_use]
    pub fn text(self, path: &str, depth: usize, serial: bool) -> String {
        let copy = format!(" ({COPY_OPTIONS}{}", if serial { COPY_SERIAL } else { "" });
        let options = match self {
            Self::CopyNodes | Self::CopyEdges | Self::CopyNodesTyped => copy + ")",
            Self::CopyEdgesTyped => copy + ", from='{from_bare}', to='{to_bare}')",
            _ => String::new(),
        };
        let text = self
            .body()
            .replace("{path}", &path.replace('\'', "\\'"))
            .replace("{depth}", &depth.to_string());
        text + &options
    }

    /// The statement as [`Self::text`] writes it, its slots bound to the identifiers of a mapping.
    #[must_use]
    pub fn bound(self, slots: &[(Slot, &Ident)], path: &str, depth: usize, serial: bool) -> String {
        bind(&self.text(path, depth, serial), slots)
    }

    /// The primary key of a node in a table its scope shares with others.
    #[must_use]
    pub fn key(scope: &Scope, id: &str) -> String {
        format!("{scope}:{id}")
    }

    /// The group of relationship tables of a type, one per pair of end labels.
    #[must_use]
    pub fn group(kind: &Ident, pairs: &[(&Ident, &Ident)]) -> String {
        let pairs = pairs
            .iter()
            .map(|(from, to)| format!("FROM {} TO {}", from.quoted(), to.quoted()))
            .collect::<Vec<_>>()
            .join(", ");
        Self::RelGroupTyped
            .body()
            .replace("{pairs}", &pairs)
            .replace("{type}", &kind.quoted())
    }
}
