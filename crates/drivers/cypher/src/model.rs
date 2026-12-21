//! The vocabulary the drivers share: engines and dialects.

use std::fmt;

use clap::ValueEnum;

/// The engines of the Cypher family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ValueEnum)]
pub enum Engine {
    Neo4j,
    Memgraph,
    Ladybug,
}

impl Engine {
    /// The name a result file carries.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Neo4j => "neo4j",
            Self::Memgraph => "memgraph",
            Self::Ladybug => "ladybug",
        }
    }
}

impl fmt::Display for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Who a server is opened as; absent, the login of the pinned test server (`bank::server`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Login<'a> {
    pub user: &'a str,
    pub password: &'a str,
}

/// How statements are written where Cypher and GQL differ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum Dialect {
    #[default]
    Cypher,
    Gql,
}

impl Dialect {
    /// What a statement of this dialect starts with: Neo4j reads GQL only under its `CYPHER 25` prefix.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Cypher => "",
            Self::Gql => "CYPHER 25 ",
        }
    }
}
