//! The slots of a typed statement and the statements every Cypher engine reads the same way.
//!
//! A label or a relationship type cannot be a parameter, so a statement carries a slot and the text is bound from the
//! [`Ident`]s of the mapping: names made by one rule, `[A-Za-z0-9_]`, never the user's own text.

use egraph_core::naming::Ident;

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
        }
    }

    fn render(self, ident: &Ident) -> String {
        match self {
            Self::Label | Self::From | Self::To | Self::Type => ident.quoted(),
            Self::FromBare | Self::ToBare => ident.as_str().to_owned(),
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

/// A statement Neo4j, Memgraph and Ladybug read alike: the graph back as the labels and types hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedStatement {
    ReadNodes,
    ReadEdges,
    Linked,
}

impl TypedStatement {
    /// The statement text, slots unbound.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::ReadNodes => {
                "MATCH (n) RETURN n.id AS id, n.label AS label, n.name AS name, n.parent AS parent, \
                 n.metrics AS metrics, n.props AS props, n.source AS source, n.traits AS traits"
            }
            Self::ReadEdges => {
                "MATCH (a)-[e]->(b) \
                 RETURN a.id AS from, b.id AS to, e.label AS label, e.weight AS weight, e.props AS props"
            }
            Self::Linked => "MATCH (a:{from})-[:{type}]->(b:{to}) RETURN a.id AS from, b.id AS to",
        }
    }
}
