//! The SPARQL protocol over HTTP, the part `QLever` and Fuseki share: a SELECT by POST, results as JSON.

use std::thread::sleep;
use std::time::{Duration, Instant};

use oxigraph::io::{RdfFormat, RdfSerializer};
use oxigraph::model::{GraphName, Triple};
use serde_json::Value;
use ureq::Agent;

use crate::bank::Statement;
use crate::error::{Error, Result};
use crate::store::Row;

const RESULTS: &str = "application/sparql-results+json";
const QUERY_TIMEOUT: Duration = Duration::from_mins(15);
/// The most a SELECT answer may weigh: ureq stops at 10 MB, and the edges out of a hub (a subgraph's last statement)
/// are more than that.
const RESULT_LIMIT: u64 = 2 << 30;

/// A SPARQL endpoint on localhost.
pub struct Endpoint {
    agent: Agent,
    url: String,
}

impl Endpoint {
    /// An endpoint answering SELECTs at `url`.
    #[must_use]
    pub fn new(url: String) -> Self {
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(QUERY_TIMEOUT))
            .build()
            .into();
        Self { agent, url }
    }

    /// Run a SELECT.
    ///
    /// # Errors
    /// The server is unreachable, answers an error status, or answers something that is not SPARQL JSON.
    pub fn select(&self, statement: &str) -> Result<Vec<Row>> {
        let mut response = self
            .agent
            .post(&self.url)
            .header("Accept", RESULTS)
            .send_form([("query", statement)])
            .map_err(|e| Error::Http(e.to_string()))?;
        let status = response.status();
        let body = response
            .body_mut()
            .with_config()
            .limit(RESULT_LIMIT)
            .read_to_string()
            .map_err(|e| Error::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(Error::Sparql(format!(
                "{status}: {}",
                body.chars().take(400).collect::<String>()
            )));
        }
        rows(&serde_json::from_str(&body)?)
    }

    /// PUT `body` to `url` as N-Triples: the Graph Store protocol replaces the graph with it.
    ///
    /// # Errors
    /// The server is unreachable or refuses the data.
    pub fn put_ntriples(&self, url: &str, body: Vec<u8>) -> Result<()> {
        let mut response = self
            .agent
            .put(url)
            .header("Content-Type", "application/n-triples")
            .send(body)
            .map_err(|e| Error::Http(e.to_string()))?;
        let status = response.status();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::Http(e.to_string()))?;
        status
            .is_success()
            .then_some(())
            .ok_or_else(|| Error::Http(format!("{status}: {text}")))
    }

    /// Poll until the endpoint answers a statement, up to `within`.
    ///
    /// # Errors
    /// It did not answer in time; the last error is carried.
    pub fn wait(&self, within: Duration) -> Result<()> {
        let start = Instant::now();
        loop {
            match self.select(&Statement::Count.render("")) {
                Ok(_) => return Ok(()),
                Err(e) if start.elapsed() > within => return Err(e),
                Err(_) => sleep(Duration::from_millis(250)),
            }
        }
    }
}

fn rows(document: &Value) -> Result<Vec<Row>> {
    let bindings = document
        .pointer("/results/bindings")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Sparql("the answer has no results.bindings".into()))?;
    Ok(bindings
        .iter()
        .map(|binding| {
            binding
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(var, term)| Some((var.clone(), term.get("value")?.as_str()?.to_owned())))
                .collect()
        })
        .collect())
}

/// The triples as one N-Triples document, the form every engine reads.
///
/// # Errors
/// A triple could not be written.
pub fn ntriples(triples: &[Triple]) -> Result<Vec<u8>> {
    let mut writer = RdfSerializer::from_format(RdfFormat::NTriples).for_writer(Vec::new());
    for triple in triples {
        writer.serialize_triple(triple).map_err(|e| Error::Rdf(e.to_string()))?;
    }
    writer.finish().map_err(|e| Error::Rdf(e.to_string()))
}

/// The triples of one graph as an N-Quads document: the default graph's are plain N-Triples, which N-Quads contains.
///
/// # Errors
/// A quad could not be written.
pub fn nquads(triples: &[Triple], graph: &GraphName) -> Result<Vec<u8>> {
    let mut writer = RdfSerializer::from_format(RdfFormat::NQuads).for_writer(Vec::new());
    for triple in triples {
        writer
            .serialize_quad(triple.as_ref().in_graph(graph.as_ref()))
            .map_err(|e| Error::Rdf(e.to_string()))?;
    }
    writer.finish().map_err(|e| Error::Rdf(e.to_string()))
}
