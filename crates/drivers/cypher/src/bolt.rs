//! The Bolt session both server engines share: a connection, statements with parameters, rows in batches.

use std::collections::BTreeSet;

use neo4rs::{BoltList, BoltMap, BoltString, BoltType, ConfigBuilder, Graph, Row, query};

use egraph_core::model::graph::{Edge, Node};
use egraph_naming::Scope;

use crate::bank::row::{COUNT, ID, VALUE, edge, node, param};
use crate::bank::typed::{Slot, TypedStatement, bind};
use crate::counts::Counts;
use crate::error::{Error, Result};
use crate::flat::{EdgeRow, NodeRow};
use crate::model::{Engine, Output, Value};

/// Where a Bolt server answers.
#[derive(Debug, Clone, Copy)]
pub struct Endpoint<'a> {
    pub uri: &'a str,
    pub user: &'a str,
    pub password: &'a str,
    pub database: &'a str,
}

/// A connection to a Bolt server.
#[derive(Clone)]
pub struct Bolt {
    graph: Graph,
}

fn string(value: &str) -> BoltType {
    BoltType::String(BoltString::new(value))
}

fn optional(value: Option<&str>) -> BoltType {
    value.map_or(BoltType::Null(neo4rs::BoltNull), string)
}

fn map<const N: usize>(pairs: [(&str, BoltType); N]) -> BoltType {
    BoltType::Map(
        pairs
            .into_iter()
            .map(|(key, value)| (BoltString::new(key), value))
            .collect::<BoltMap>(),
    )
}

/// A node row as a statement parameter.
#[must_use]
pub fn node_param(row: &NodeRow) -> BoltType {
    map([
        (node::ID, string(&row.id)),
        (node::LABEL, string(&row.label)),
        (node::NAME, string(&row.name)),
        (node::PARENT, optional(row.parent.as_deref())),
        (node::METRICS, string(&row.metrics)),
        (node::PROPS, optional(row.props.as_deref())),
        (node::SOURCE, optional(row.source.as_deref())),
        (node::TRAITS, string(&row.traits)),
    ])
}

/// An edge row as a statement parameter.
#[must_use]
pub fn edge_param(row: &EdgeRow) -> BoltType {
    map([
        (edge::FROM, string(&row.from)),
        (edge::TO, string(&row.to)),
        (edge::LABEL, string(&row.label)),
        (edge::WEIGHT, BoltType::from(row.weight)),
        (edge::PROPS, optional(row.props.as_deref())),
    ])
}

/// The statement parameters of nodes, one made per pull.
pub fn node_params<'g>(nodes: impl Iterator<Item = &'g Node> + 'g) -> impl Iterator<Item = Result<BoltType>> + 'g {
    nodes.map(|node| NodeRow::of(node).map(|row| node_param(&row)))
}

/// The statement parameters of edges, one made per pull.
pub fn edge_params<'g>(edges: impl Iterator<Item = &'g Edge> + 'g) -> impl Iterator<Item = Result<BoltType>> + 'g {
    edges.map(|edge| EdgeRow::of(edge).map(|row| edge_param(&row)))
}

/// Rows as lists of `size`, the last one shorter, each made when pulled: one list lives at a time.
pub fn chunked(
    mut rows: impl Iterator<Item = Result<BoltType>>,
    size: usize,
) -> impl Iterator<Item = Result<BoltType>> {
    std::iter::from_fn(move || {
        let batch: Result<Vec<BoltType>> = rows.by_ref().take(size).collect();
        match batch {
            Ok(list) if list.is_empty() => None,
            other => Some(other.map(|list| BoltType::List(BoltList::from(list)))),
        }
    })
}

/// A node row read back.
///
/// # Errors
/// A column that is missing or of another type.
pub fn node_row(row: &Row) -> Result<NodeRow> {
    Ok(NodeRow {
        id: row.get(node::ID)?,
        label: row.get(node::LABEL)?,
        name: row.get(node::NAME)?,
        parent: row.get(node::PARENT)?,
        metrics: row.get(node::METRICS)?,
        props: row.get(node::PROPS)?,
        source: row.get(node::SOURCE)?,
        traits: row.get(node::TRAITS)?,
    })
}

/// An edge row read back.
///
/// # Errors
/// A column that is missing or of another type.
pub fn edge_row(row: &Row) -> Result<EdgeRow> {
    Ok(EdgeRow {
        from: row.get(edge::FROM)?,
        to: row.get(edge::TO)?,
        label: row.get(edge::LABEL)?,
        weight: row.get(edge::WEIGHT)?,
        props: row.get(edge::PROPS)?,
    })
}

/// The `id` and `value` columns of an algorithm row; `real` reads the value as a number with a fraction.
///
/// # Errors
/// A value that is neither an integer nor a float.
pub fn output_entry(row: &Row, real: bool) -> Result<(String, Value)> {
    let id: String = row.get(ID)?;
    let value = match (row.get::<i64>(VALUE), real) {
        (Ok(int), false) => Value::Int(int),
        (Ok(int), true) => Value::Real(real_of(int)),
        (Err(_), _) => Value::Real(row.get::<f64>(VALUE)?),
    };
    Ok((id, value))
}

#[allow(clippy::cast_precision_loss, reason = "a distance or a score is far under 2^53")]
const fn real_of(int: i64) -> f64 {
    int as f64
}

impl Bolt {
    /// Connects and authenticates.
    ///
    /// # Errors
    /// The server does not answer, or refuses the credentials.
    pub async fn connect(endpoint: Endpoint<'_>) -> Result<Self> {
        let config = ConfigBuilder::default()
            .uri(endpoint.uri)
            .user(endpoint.user)
            .password(endpoint.password)
            .db(endpoint.database)
            .build()?;
        Ok(Self {
            graph: Graph::connect(config).await?,
        })
    }

    /// Runs a statement and drops its rows.
    ///
    /// # Errors
    /// The server refuses the statement.
    pub async fn run(&self, text: &str, params: Vec<(&str, BoltType)>) -> Result<()> {
        Ok(self
            .graph
            .run(
                params
                    .into_iter()
                    .fold(query(text), |q, (key, value)| q.param(key, value)),
            )
            .await?)
    }

    /// Runs a statement and collects its rows.
    ///
    /// # Errors
    /// The server refuses the statement, or the stream breaks.
    pub async fn rows(&self, text: &str, params: Vec<(&str, BoltType)>) -> Result<Vec<Row>> {
        let mut stream = self
            .graph
            .execute(
                params
                    .into_iter()
                    .fold(query(text), |q, (key, value)| q.param(key, value)),
            )
            .await?;
        let mut rows = Vec::new();
        while let Some(row) = stream.next().await? {
            rows.push(row);
        }
        Ok(rows)
    }

    /// The first column named `version` of a statement's only row.
    ///
    /// # Errors
    /// No row, or no such column.
    pub async fn version(&self, text: &str) -> Result<String> {
        let rows = self.rows(text, Vec::new()).await?;
        rows.first()
            .ok_or_else(|| Error::Shape("version query returned no row".to_owned()))?
            .get(crate::bank::row::VERSION)
            .map_err(Error::from)
    }

    /// The count a statement returns in its only row.
    async fn count(&self, text: &str, scope: &str) -> Result<u64> {
        let rows = self.rows(text, vec![(param::SCOPE, string(scope))]).await?;
        let found: i64 = rows
            .first()
            .ok_or_else(|| Error::Shape("a count returned no row".to_owned()))?
            .get(COUNT)?;
        u64::try_from(found).map_err(|_| Error::Shape(format!("a negative count: {found}")))
    }

    /// How many nodes of each label and edges of each type `like` names a scope holds.
    ///
    /// # Errors
    /// The server refuses a statement.
    pub async fn counts(&self, like: &Counts, scope: &Scope) -> Result<Counts> {
        let mut counts = Counts::default();
        for label in like.nodes.keys() {
            let text = bind(TypedStatement::CountNodes.text(), &[(Slot::Label, label)]);
            counts
                .nodes
                .insert(label.clone(), self.count(&text, scope.as_str()).await?);
        }
        for kind in like.edges.keys() {
            let text = bind(TypedStatement::CountEdges.text(), &[(Slot::Type, kind)]);
            counts
                .edges
                .insert(kind.clone(), self.count(&text, scope.as_str()).await?);
        }
        Ok(counts)
    }

    /// Runs a statement once per `size` rows, the rows as its `$rows` parameter. The rows are pulled as the batches
    /// are sent: the load holds one batch, not the graph.
    ///
    /// # Errors
    /// A row cannot be made, or the server refuses a batch.
    pub async fn batches(&self, text: &str, rows: impl Iterator<Item = Result<BoltType>>, size: usize) -> Result<()> {
        self.batches_with(text, rows, size, Vec::new()).await
    }

    /// [`Self::batches`] with `params` beside `$rows` in every request.
    ///
    /// # Errors
    /// A row cannot be made, or the server refuses a batch.
    pub async fn batches_with(
        &self,
        text: &str,
        rows: impl Iterator<Item = Result<BoltType>>,
        size: usize,
        params: Vec<(&str, BoltType)>,
    ) -> Result<()> {
        for list in chunked(rows, size) {
            self.run(text, [vec![(param::ROWS, list?)], params.clone()].concat())
                .await?;
        }
        Ok(())
    }
}

/// The `from` and `to` ids of the rows a `Linked` statement returns.
///
/// # Errors
/// A row without its `from` or `to`.
pub fn pairs(rows: &[Row]) -> Result<BTreeSet<(String, String)>> {
    rows.iter()
        .map(|row| Ok((row.get(edge::FROM)?, row.get(edge::TO)?)))
        .collect()
}

/// The `value` column of a user's own statement, as text.
///
/// # Errors
/// A row without a text `value`.
#[cfg(feature = "raw")]
pub fn values(rows: &[Row]) -> Result<BTreeSet<String>> {
    rows.iter().map(|row| row.get(VALUE).map_err(Error::from)).collect()
}

/// The sorted output of algorithm rows.
///
/// # Errors
/// A row without its `id` or `value`.
pub fn output(rows: &[Row], real: bool) -> Result<Output> {
    rows.iter().map(|row| output_entry(row, real)).collect()
}

/// Whether a server's version starts with the one the statements were measured against.
///
/// # Errors
/// A different version.
pub fn pinned(engine: Engine, found: &str, pinned: &'static str) -> Result<()> {
    found.starts_with(pinned).then_some(()).ok_or_else(|| Error::Version {
        engine,
        found: found.to_owned(),
        pinned,
    })
}
