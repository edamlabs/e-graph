//! The slots of a typed statement and the statements every Cypher engine reads the same way.
//!
//! A label or a relationship type cannot be a parameter, so a statement carries a slot and the text is bound from the
//! [`Ident`]s of the mapping: names made by one rule, `[A-Za-z0-9_]`, never the user's own text.

use egraph_naming::Ident;

/// Where an identifier goes in a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// A node label, in backticks.
    Label,
    /// The label at the start of a relationship, in backticks.
    From,
    /// The label at the end of a relationship, in backticks.
    To,
    /// A relationship type, in backticks.
    Type,
    /// The start label as a bare word, for a value inside quotes.
    FromBare,
    /// The end label as a bare word, for a value inside quotes.
    ToBare,
    /// The relationship type as a bare word, for a name inside quotes.
    TypeBare,
}

impl Slot {
    const fn marker(self) -> &'static str {
        match self {
            Self::Label => "{label}",
            Self::From => "{from}",
            Self::To => "{to}",
            Self::Type => "{type}",
            Self::FromBare => "{from_bare}",
            Self::ToBare => "{to_bare}",
            Self::TypeBare => "{type_bare}",
        }
    }

    fn render(self, ident: &Ident) -> String {
        match self {
            Self::Label | Self::From | Self::To | Self::Type => ident.quoted(),
            Self::FromBare | Self::ToBare | Self::TypeBare => ident.as_str().to_owned(),
        }
    }
}

/// The text with every slot given replaced by its identifier.
#[must_use]
pub fn bind(text: &str, slots: &[(Slot, &Ident)]) -> String {
    slots.iter().fold(text.to_owned(), |text, (slot, ident)| {
        text.replace(slot.marker(), &slot.render(ident))
    })
}

/// The text of `{rel}` in a hop: a colon and the quoted type, or nothing when the hop follows every type.
#[must_use]
pub fn bind_rel(text: &str, kind: Option<&Ident>) -> String {
    text.replace(
        "{rel}",
        &kind.map_or_else(String::new, |kind| format!(":{}", kind.quoted())),
    )
}

/// The label every node a typed ingest writes carries beside its own, and the name of the table on Ladybug that
/// lists the scopes: what tells the importer's nodes from the user's. A document label named like it is refused.
pub const MARKER: &str = "EGraph";

/// A statement Neo4j and Memgraph read alike: the graph of one scope back as the labels and types hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedStatement {
    ReadNodes,
    ReadEdges,
    Linked,
    CountNodes,
    CountEdges,
    /// The nodes of `$ids` in the scope, as `ReadNodes` returns them.
    NodesOf,
    /// The edges between two nodes of `$ids`, as `ReadEdges` returns them.
    EdgesAmong,
    /// The ids one edge out of `$ids`, over `{rel}`, as `from` and `to`; each id is an index seek, never a scan.
    HopOut,
    /// The ids one edge into `$ids`.
    HopIn,
    /// The ids one edge from `$ids` either way.
    HopBoth,
    /// [`Self::Linked`] where the node at the end is named `$name`.
    LinkedNamed,
}

impl TypedStatement {
    /// The statement text, slots unbound.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::ReadNodes => {
                "MATCH (n:EGraph {scope: $scope}) RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdges => {
                "MATCH (a:EGraph {scope: $scope})-[e]->(b:EGraph {scope: $scope}) \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::Linked => {
                "MATCH (a:EGraph:{from} {scope: $scope})-[:{type}]->(b:EGraph:{to} {scope: $scope}) \
                 RETURN a.id AS from, b.id AS to"
            }
            Self::NodesOf => {
                "MATCH (n:EGraph {scope: $scope}) WHERE n.id IN $ids \
                 RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::EdgesAmong => {
                "UNWIND $ids AS i MATCH (a:EGraph {scope: $scope, id: i})-[e]->(b:EGraph {scope: $scope}) WHERE b.id IN $ids \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::HopOut => {
                "UNWIND $ids AS i MATCH (a:EGraph {scope: $scope, id: i})-[e{rel}]->(b:EGraph {scope: $scope}) \
                 RETURN DISTINCT a.id AS from, b.id AS to"
            }
            Self::HopIn => {
                "UNWIND $ids AS i MATCH (a:EGraph {scope: $scope, id: i})<-[e{rel}]-(b:EGraph {scope: $scope}) \
                 RETURN DISTINCT a.id AS from, b.id AS to"
            }
            Self::HopBoth => {
                "UNWIND $ids AS i MATCH (a:EGraph {scope: $scope, id: i})-[e{rel}]-(b:EGraph {scope: $scope}) \
                 RETURN DISTINCT a.id AS from, b.id AS to"
            }
            Self::LinkedNamed => {
                "MATCH (a:EGraph:{from} {scope: $scope})-[:{type}]->(b:EGraph:{to} {scope: $scope, name: $name}) \
                 RETURN a.id AS from, b.id AS to"
            }
            Self::CountNodes => "MATCH (n:EGraph:{label} {scope: $scope}) RETURN count(n) AS count",
            Self::CountEdges => {
                "MATCH (:EGraph {scope: $scope})-[e:{type}]->(:EGraph {scope: $scope}) RETURN count(e) AS count"
            }
        }
    }
}
