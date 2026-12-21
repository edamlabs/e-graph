//! Neo4j's offline importer: the files it reads and the command that reads them. Shell text, not Cypher, so it has
//! its own bank.

/// A file `neo4j-admin database import full` reads, by what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminFile {
    Nodes,
    Relationships,
}

impl AdminFile {
    /// The file's name inside the staging directory.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nodes => "nodes.csv",
            Self::Relationships => "relationships.csv",
        }
    }

    /// The header line: `:ID`, `:LABEL`, `:START_ID`, `:END_ID` and `:TYPE` are the importer's own columns, the rest
    /// are the properties of `ingest::flat::NodeRow` and `ingest::flat::EdgeRow` in the order the writers give them.
    #[must_use]
    pub const fn header(self) -> &'static str {
        match self {
            Self::Nodes => "id:ID,scope,label,name,parent,metrics,props,source,traits,:LABEL",
            Self::Relationships => ":START_ID,:END_ID,:TYPE,label,weight:double,props",
        }
    }
}

/// The importer's command, up to the files: a quoted field may hold a line break.
pub const IMPORT: [&str; 5] = ["neo4j-admin", "database", "import", "full", "--multiline-fields=true"];

/// The command with its two files in `dir` (as the importer sees it) and the database it creates.
#[must_use]
pub fn import(dir: &str, database: &str) -> Vec<String> {
    IMPORT
        .iter()
        .map(|part| (*part).to_owned())
        .chain([
            format!("--nodes={dir}/{}", AdminFile::Nodes.name()),
            format!("--relationships={dir}/{}", AdminFile::Relationships.name()),
            database.to_owned(),
        ])
        .collect()
}
