//! Neo4j and Memgraph read over Bolt: the same statements, but for the shortest path, whose text each bank holds.

use std::collections::BTreeSet;

use kernel::model::graph::{Edge, Node};
use neo4rs::{BoltList, BoltString, BoltType};
use port::names::Ident;
use port::retrieve::{Answer, Direction, Path, Retrieve};

use crate::bank::memgraph::MemgraphStatement;
use crate::bank::neo4j::Neo4jStatement;
use crate::bank::row::param;
use crate::bank::typed::{Slot, TypedStatement, bind, bind_rel};
use crate::engine::bolt::{self, Bolt};
use crate::engine::memgraph::MemgraphDriver;
use crate::engine::neo4j::Neo4jDriver;
use crate::error::Result;
use crate::mapping::Mapping;
use crate::retrieve::{Reader, answer};

/// A Bolt session reading one scope, its shortest-path statement given.
struct BoltReader<'a> {
    bolt: &'a Bolt,
    mapping: &'a Mapping,
    path: String,
}

fn strings(ids: &[String]) -> BoltType {
    BoltType::List(BoltList::from(
        ids.iter()
            .map(|id| BoltType::String(BoltString::new(id)))
            .collect::<Vec<_>>(),
    ))
}

impl BoltReader<'_> {
    fn scope(&self) -> Result<(&'static str, BoltType)> {
        Ok((param::SCOPE, BoltType::from(self.mapping.scope()?.as_str())))
    }

    fn with_ids(&self, ids: &[String]) -> Result<Vec<(&'static str, BoltType)>> {
        Ok(vec![self.scope()?, (param::IDS, strings(ids))])
    }
}

impl Reader for BoltReader<'_> {
    fn mapping(&self) -> &Mapping {
        self.mapping
    }

    async fn nodes(&self, ids: &[String]) -> Result<Vec<Node>> {
        let rows = self
            .bolt
            .rows(TypedStatement::NodesOf.text(), self.with_ids(ids)?)
            .await?;
        rows.iter().map(|row| bolt::node_row(row)?.into_node()).collect()
    }

    async fn edges(&self, ids: &[String]) -> Result<Vec<Edge>> {
        let rows = self
            .bolt
            .rows(TypedStatement::EdgesAmong.text(), self.with_ids(ids)?)
            .await?;
        rows.iter().map(|row| bolt::edge_row(row)?.into_edge()).collect()
    }

    async fn hops(
        &self,
        ids: &[String],
        direction: Direction,
        kind: Option<&Ident>,
    ) -> Result<BTreeSet<(String, String)>> {
        let statement = match direction {
            Direction::Out => TypedStatement::HopOut,
            Direction::In => TypedStatement::HopIn,
            Direction::Both => TypedStatement::HopBoth,
        };
        bolt::pairs(
            &self
                .bolt
                .rows(&bind_rel(statement.text(), kind), self.with_ids(ids)?)
                .await?,
        )
    }

    async fn linked(
        &self,
        from: &Ident,
        kind: &Ident,
        to: &Ident,
        name: Option<&str>,
    ) -> Result<BTreeSet<(String, String)>> {
        let (statement, named) = match name {
            Some(name) => (TypedStatement::LinkedNamed, vec![(param::NAME, BoltType::from(name))]),
            None => (TypedStatement::Linked, Vec::new()),
        };
        let text = bind(
            statement.text(),
            &[(Slot::From, from), (Slot::Type, kind), (Slot::To, to)],
        );
        bolt::pairs(&self.bolt.rows(&text, [vec![self.scope()?], named].concat()).await?)
    }

    async fn path(&self, from: &str, to: &str) -> Result<Option<Path>> {
        let rows = self
            .bolt
            .rows(
                &self.path,
                vec![
                    self.scope()?,
                    (param::FROM, BoltType::from(from)),
                    (param::TO, BoltType::from(to)),
                ],
            )
            .await?;
        Ok(rows
            .first()
            .map(|row| row.get::<Vec<String>>(param::IDS).map(Path::new))
            .transpose()?
            .flatten())
    }
}

impl Neo4jDriver {
    /// The answer to a retrieval request, read inside the scope: Cypher by default, the GQL path form under
    /// [`crate::model::Dialect::Gql`].
    ///
    /// # Errors
    /// The mapping is flat or has no scope, a label or type has no name, or the server refuses a statement.
    pub async fn retrieve(&self, request: &Retrieve) -> Result<Answer> {
        let reader = BoltReader {
            bolt: &self.bolt,
            mapping: &self.mapping,
            path: Neo4jStatement::PathTyped.text(self.dialect),
        };
        answer(&reader, request).await
    }
}

impl MemgraphDriver {
    /// The answer to a retrieval request, read inside the scope.
    ///
    /// # Errors
    /// The mapping is flat or has no scope, a label or type has no name, or the server refuses a statement.
    pub async fn retrieve(&self, request: &Retrieve) -> Result<Answer> {
        let reader = BoltReader {
            bolt: &self.bolt,
            mapping: &self.mapping,
            path: MemgraphStatement::PathTyped.text().to_owned(),
        };
        answer(&reader, request).await
    }
}
