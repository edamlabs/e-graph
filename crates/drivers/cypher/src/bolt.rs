//! The Bolt session both server engines share: a connection, statements with parameters, rows in batches.

use std::collections::BTreeSet;

use neo4rs::{BoltList, BoltMap, BoltString, BoltType, ConfigBuilder, Graph, Row, query};

use crate::bank::row::{ID, VALUE, edge, node, param};
use crate::error::{Error, Result};
use crate::flat::{EdgeRow, NodeRow};
use crate::model::{Engine, Output, Value};

/// Where a Bolt server answers.
#[derive(Debug, Clone, Copy)]
pub struct Endpoint {
    pub uri: &'static str,
    pub user: &'static str,
    pub password: &'static str,
    pub database: &'static str,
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
    pub async fn connect(endpoint: Endpoint) -> Result<Self> {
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

    /// Runs a statement once per `size` rows, the rows as its `$rows` parameter.
    ///
    /// # Errors
    /// The server refuses a batch.
    pub async fn batches(&self, text: &str, rows: Vec<BoltType>, size: usize) -> Result<()> {
        self.batches_with(text, rows, size, Vec::new()).await
    }

    /// [`Self::batches`] with `params` beside `$rows` in every request.
    ///
    /// # Errors
    /// The server refuses a batch.
    pub async fn batches_with(
        &self,
        text: &str,
        rows: Vec<BoltType>,
        size: usize,
        params: Vec<(&str, BoltType)>,
    ) -> Result<()> {
        for chunk in rows.chunks(size) {
            let list = BoltType::List(BoltList::from(chunk.to_vec()));
            self.run(text, [vec![(param::ROWS, list)], params.clone()].concat())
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
