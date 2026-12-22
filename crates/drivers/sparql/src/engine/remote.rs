//! A SPARQL 1.1 endpoint the user runs: SELECTs by the query protocol, writes by the Graph Store protocol. The driver
//! starts nothing and removes nothing; a typed ingest replaces its scope's named graph and touches no other.

use oxigraph::model::{GraphName, NamedNode};

use crate::bank::{DATA_GRAPH, Statement};
use crate::engine::http::{Endpoint, graph_url};
use crate::error::Result;
use crate::store::{Row, Triples, Triplestore};

/// The user and password an endpoint asks for, sent as HTTP basic authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub user: String,
    pub password: String,
}

/// Where a user's store answers: the query URL, the Graph Store URL, and the login when it wants one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub query: String,
    pub store: String,
    pub login: Option<Login>,
}

/// A store at a user's endpoint.
pub struct RemoteStore {
    endpoint: Endpoint,
    store: String,
}

impl RemoteStore {
    /// The endpoint of `remote`, asked once so a wrong URL or login fails here and not at the first question.
    ///
    /// # Errors
    /// The endpoint is unreachable or refuses the probe.
    pub fn open(remote: Remote) -> Result<Self> {
        let endpoint = Endpoint::new(remote.query);
        let endpoint = match &remote.login {
            Some(login) => endpoint.login(&login.user, &login.password),
            None => endpoint,
        };
        endpoint.select(&Statement::Probe.render(""))?;
        Ok(Self {
            endpoint,
            store: remote.store,
        })
    }
}

impl Triplestore for RemoteStore {
    fn version(&self) -> String {
        format!("remote {}", self.endpoint.url())
    }

    fn load(&mut self, triples: Triples<'_>) -> Result<()> {
        self.replace(GraphName::NamedNode(NamedNode::new_unchecked(DATA_GRAPH)), triples)
    }

    fn replace(&mut self, graph: GraphName, triples: Triples<'_>) -> Result<()> {
        self.endpoint.put_ntriples(&graph_url(&self.store, &graph), triples)
    }

    fn select(&self, statement: &str) -> Result<Vec<Row>> {
        self.endpoint.select(statement)
    }

    fn rss_kb(&self) -> u64 {
        0
    }
}

#[cfg(test)]
mod tests;
