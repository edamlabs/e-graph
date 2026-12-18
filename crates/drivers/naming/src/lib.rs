//! The names a graph's labels take in a typed store: one rule for every driver, injective or refused.
//!
//! A node label becomes `PascalCase`, an edge label `UPPER_SNAKE`. A label is cut into words at every character that is
//! not an ASCII letter or digit (so `my-label`, `my_label` and `my label` are the same two words) and at every
//! lower-to-upper step (`myLabel`, `HTTPServer` into `HTTP` and `Server`); what survives is `[A-Za-z0-9_]`, which no
//! Cypher, GQL or IRI local name has to escape. A label with no word, or whose name would not start with a letter, has
//! no name and is refused; so are two labels of one kind with the same name, and a prefix with no name.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use egraph_core::model::graph::Graph;

pub mod retrieve;

/// How a driver writes a graph into a store.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Real labels and types, named by [`Names`], with the document's own labels kept as properties.
    #[default]
    Typed,
    /// One label and one type for all, the document's labels as properties: what the bench measures.
    Flat,
}

impl Mode {
    /// The word on a command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Typed => "typed",
            Self::Flat => "flat",
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "typed" => Ok(Self::Typed),
            "flat" => Ok(Self::Flat),
            other => Err(format!("`{other}` is not a mode: typed or flat")),
        }
    }
}

/// What a label labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Node,
    Edge,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Node => "node",
            Self::Edge => "edge",
        })
    }
}

/// Why a graph's labels cannot be named.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NamingError {
    #[error("{kind} label `{label}` has no name: it needs a letter first, then ASCII letters or digits")]
    Unnameable { kind: Kind, label: String },
    #[error("the prefix `{0}` has no name: it needs a letter first, then ASCII letters or digits")]
    Prefix(String),
    #[error("{kind} labels {labels:?} are all named `{name}`")]
    Collision {
        kind: Kind,
        name: String,
        labels: Vec<String>,
    },
    #[error("node label `{node}` and edge label `{edge}` are both named `{name}`, in one namespace")]
    Overlap { name: String, node: String, edge: String },
    #[error("a subgraph reaches 1 to 3 hops, not {0}")]
    Hops(u8),
    #[error("the scope `{0}` has no name: ASCII letters, digits, `_` and `-`, not starting with `-`, and not empty")]
    Scope(String),
}

/// What an ingest owns in a store it shares: a typed ingest replaces what its own scope wrote and nothing else.
///
/// A word of ASCII letters, digits, `_` and `-` (not starting with `-`): it is a property value, an IRI segment and a
/// key part with no escaping, and it holds no `:` so that `scope:id` is injective.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Scope(String);

impl Scope {
    /// The scope as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Scope {
    type Err = NamingError;

    fn from_str(text: &str) -> Result<Self, NamingError> {
        let word = !text.starts_with('-')
            && !text.is_empty()
            && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        word.then(|| Self(text.to_owned()))
            .ok_or_else(|| NamingError::Scope(text.to_owned()))
    }
}

/// A name made by this rule: `[A-Za-z0-9_]`, so it is a label, a type or an IRI local name without escaping.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ident(String);

impl Ident {
    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name in backticks, how Cypher and GQL take a label that may be a keyword.
    #[must_use]
    pub fn quoted(&self) -> String {
        format!("`{}`", self.0)
    }
}

impl fmt::Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut open = false;
    for (at, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            open = false;
            continue;
        }
        let before = at.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(at + 1).copied();
        let lower_to_upper =
            c.is_ascii_uppercase() && before.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        let acronym_end = c.is_ascii_uppercase()
            && before.is_some_and(|b| b.is_ascii_uppercase())
            && after.is_some_and(|a| a.is_ascii_lowercase());
        match (open && !(lower_to_upper || acronym_end), words.last_mut()) {
            (true, Some(word)) => word.push(c),
            _ => words.push(c.to_string()),
        }
        open = true;
    }
    words
}

fn named(text: String) -> Option<String> {
    text.starts_with(|c: char| c.is_ascii_alphabetic()).then_some(text)
}

/// `PascalCase` of a label, or `None` when it has no name.
#[must_use]
pub fn pascal(label: &str) -> Option<String> {
    named(
        words(label)
            .iter()
            .map(|word| word[..1].to_ascii_uppercase() + &word[1..])
            .collect(),
    )
}

/// `UPPER_SNAKE` of a label, or `None` when it has no name.
#[must_use]
pub fn upper_snake(label: &str) -> Option<String> {
    named(words(label).join("_").to_ascii_uppercase())
}

impl Ident {
    /// The name `label` takes as a `kind`, with `prefix` before it in the kind's case (`Code` and `Module` are
    /// `CodeModule`, `Code` and `imports` are `CODE_IMPORTS`).
    ///
    /// # Errors
    /// The label or the prefix has no name.
    pub fn of(kind: Kind, label: &str, prefix: Option<&str>) -> Result<Self, NamingError> {
        let (case, joint): (fn(&str) -> Option<String>, &str) = match kind {
            Kind::Node => (pascal, ""),
            Kind::Edge => (upper_snake, "_"),
        };
        let head = prefix
            .map(|text| {
                case(text)
                    .map(|name| name + joint)
                    .ok_or_else(|| NamingError::Prefix(text.to_owned()))
            })
            .transpose()?
            .unwrap_or_default();
        case(label)
            .map(|name| Self(head + &name))
            .ok_or_else(|| NamingError::Unnameable {
                kind,
                label: label.to_owned(),
            })
    }
}

/// The identifier of every label a graph uses, one rule for nodes and one for edges, injective by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    nodes: BTreeMap<String, Ident>,
    edges: BTreeMap<String, Ident>,
}

impl Names {
    /// The names of `graph`'s labels, each as [`Ident::of`] gives it.
    ///
    /// # Errors
    /// A label or the prefix with no name, or two labels of one kind with the same name.
    pub fn of(graph: &Graph, prefix: Option<&str>) -> Result<Self, NamingError> {
        Ok(Self {
            nodes: Self::table(Kind::Node, graph.nodes.iter().map(|node| node.label.as_str()), prefix)?,
            edges: Self::table(Kind::Edge, graph.edges.iter().map(|edge| edge.label.as_str()), prefix)?,
        })
    }

    fn table<'a>(
        kind: Kind,
        mut labels: impl Iterator<Item = &'a str>,
        prefix: Option<&str>,
    ) -> Result<BTreeMap<String, Ident>, NamingError> {
        // ### One entry per distinct label, made on first sight: collecting a pair per node or edge holds the whole graph.
        let table = labels.try_fold(BTreeMap::new(), |mut table, label| {
            if !table.contains_key(label) {
                table.insert(label.to_owned(), Ident::of(kind, label, prefix)?);
            }
            Ok::<_, NamingError>(table)
        })?;
        let mut by_name: BTreeMap<&Ident, Vec<&String>> = BTreeMap::new();
        for (label, ident) in &table {
            by_name.entry(ident).or_default().push(label);
        }
        by_name
            .into_iter()
            .find(|(_, labels)| labels.len() > 1)
            .map_or(Ok(()), |(ident, labels)| {
                Err(NamingError::Collision {
                    kind,
                    name: ident.0.clone(),
                    labels: labels.into_iter().cloned().collect(),
                })
            })?;
        Ok(table)
    }

    /// The name of a node label of the graph.
    #[must_use]
    pub fn node(&self, label: &str) -> Option<&Ident> {
        self.nodes.get(label)
    }

    /// The name of an edge label of the graph.
    #[must_use]
    pub fn edge(&self, label: &str) -> Option<&Ident> {
        self.edges.get(label)
    }

    /// For a store that keeps nodes and edges in one namespace (an IRI base): no node and edge may share a name.
    ///
    /// # Errors
    /// A node label and an edge label with the same name.
    pub fn disjoint(&self) -> Result<(), NamingError> {
        self.nodes
            .iter()
            .find_map(|(node, ident)| {
                self.edges
                    .iter()
                    .find(|(_, other)| *other == ident)
                    .map(|(edge, _)| NamingError::Overlap {
                        name: ident.0.clone(),
                        node: node.clone(),
                        edge: edge.clone(),
                    })
            })
            .map_or(Ok(()), Err)
    }
}
