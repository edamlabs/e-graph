//! The SPARQL protocol over HTTP, the part `QLever` and Fuseki share: a SELECT by POST, results as JSON.

use std::io::{self, Read, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use oxigraph::model::GraphName;
use serde_json::Value;
use ureq::{Agent, RequestBuilder, SendBody};

use crate::bank::Statement;
use crate::error::{Error, Result};
use crate::store::{Row, Triples};

const RESULTS: &str = "application/sparql-results+json";
const QUERY_TIMEOUT: Duration = Duration::from_mins(15);
/// The most a SELECT answer may weigh: ureq stops at 10 MB, and the edges out of a hub (a subgraph's last statement)
/// are more than that.
const RESULT_LIMIT: u64 = 2 << 30;

/// A SPARQL endpoint, and the login it is asked with when it wants one.
pub struct Endpoint {
    agent: Agent,
    url: String,
    authorization: Option<String>,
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
        Self {
            agent,
            url,
            authorization: None,
        }
    }

    /// The same endpoint, every request sent with `user` and `password` as HTTP basic authentication.
    #[must_use]
    pub fn login(self, user: &str, password: &str) -> Self {
        Self {
            authorization: Some(format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))),
            ..self
        }
    }

    /// The query URL.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    fn signed<B>(&self, request: RequestBuilder<B>) -> RequestBuilder<B> {
        match &self.authorization {
            Some(value) => request.header("Authorization", value),
            None => request,
        }
    }

    /// Run a SELECT.
    ///
    /// # Errors
    /// The server is unreachable, answers an error status, or answers something that is not SPARQL JSON.
    pub fn select(&self, statement: &str) -> Result<Vec<Row>> {
        let mut response = self
            .signed(self.agent.post(&self.url))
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

    /// PUT `triples` to `url` as N-Triples, streamed (chunked) as they are made: the Graph Store protocol replaces the
    /// graph with them.
    ///
    /// # Errors
    /// A triple failed, or the server is unreachable or refuses the data.
    pub fn put_ntriples(&self, url: &str, triples: Triples<'_>) -> Result<()> {
        let mut body = NTriples::new(triples);
        let sent = self
            .signed(self.agent.put(url))
            .header("Content-Type", "application/n-triples")
            .send(SendBody::from_reader(&mut body));
        // ### A triple that failed ends the body with an I/O error: the triple's error is the cause, the client's the symptom.
        let mut response = sent.map_err(|e| body.failure().unwrap_or_else(|| Error::Http(e.to_string())))?;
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

/// The Graph Store protocol's address of `graph` under the service at `base`: `?graph=<iri>` or `?default`. The driver's
/// IRIs are built from its own namespace and checked names, so none carries a character the query would need escaped.
#[must_use]
pub fn graph_url(base: &str, graph: &GraphName) -> String {
    match graph {
        GraphName::NamedNode(name) => format!("{base}?graph={}", name.as_str()),
        _ => format!("{base}?default"),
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

/// The triples of one graph written as N-Quads, one line each as they are pulled (the default graph's are plain
/// N-Triples, which N-Quads contains): a writer that streams, so nothing but one line is held.
///
/// # Errors
/// A triple failed, or the writer did.
pub fn nquads(triples: Triples<'_>, graph: &GraphName, out: &mut impl Write) -> Result<()> {
    triples
        .into_iter()
        .try_for_each(|triple| Ok(writeln!(out, "{} .", triple?.as_ref().in_graph(graph.as_ref()))?))
}

/// How much N-Triples [`NTriples`] makes before it hands it out.
const CHUNK: usize = 64 << 10;

/// The triples as an N-Triples document read as it is made: a request body that never holds the graph, only a chunk.
/// A failing triple ends the read with an I/O error; [`Self::failure`] has the real one.
pub struct NTriples<'a> {
    triples: Triples<'a>,
    pending: Vec<u8>,
    at: usize,
    failure: Option<Error>,
}

impl<'a> NTriples<'a> {
    /// A document of `triples`, none pulled yet.
    #[must_use]
    pub fn new(triples: Triples<'a>) -> Self {
        Self {
            triples,
            pending: Vec::with_capacity(CHUNK + 4096),
            at: 0,
            failure: None,
        }
    }

    /// Why the document ended early, if it did.
    #[must_use]
    pub fn failure(self) -> Option<Error> {
        self.failure
    }

    /// The next chunk of lines; empty when the triples are done.
    fn fill(&mut self) -> io::Result<()> {
        self.pending.clear();
        self.at = 0;
        while self.pending.len() < CHUNK {
            match self.triples.next() {
                None => break,
                Some(Ok(triple)) => writeln!(self.pending, "{triple} .")?,
                Some(Err(error)) => {
                    self.failure = Some(error);
                    return Err(io::Error::other("a triple could not be made"));
                }
            }
        }
        Ok(())
    }
}

impl Read for NTriples<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at == self.pending.len() {
            self.fill()?;
        }
        let taken = out.len().min(self.pending.len() - self.at);
        out[..taken].copy_from_slice(&self.pending[self.at..self.at + taken]);
        self.at += taken;
        Ok(taken)
    }
}
