//! Apache Jena Fuseki in a container: data goes in through the Graph Store protocol, queries through `/ds/sparql`.

use std::path::Path;
use std::time::Duration;

use oxigraph::model::{GraphName, NamedNode, Triple};

use crate::bank::{DATA_GRAPH, FUSEKI_CONTAINER, FUSEKI_IMAGE, FUSEKI_PORT};
use crate::engine::docker::Container;
use crate::engine::http::{Endpoint, ntriples};
use crate::error::{Error, Result};
use crate::store::{Row, Triplestore};

const READY: Duration = Duration::from_secs(120);

/// A Fuseki server of this driver's own, removed when dropped.
pub struct FusekiStore {
    container: Container,
    endpoint: Endpoint,
    base: String,
    version: String,
}

impl FusekiStore {
    /// Start the container and wait until it answers. The image serves a TDB2 dataset `ds` with `unionDefaultGraph`,
    /// so the data goes into a named graph that the default graph of every query then unites.
    ///
    /// # Errors
    /// Docker refused or the server did not answer in time (its last log lines ride in the error).
    pub fn open(records: &Path) -> Result<Self> {
        let options = [
            "-p".to_owned(),
            format!("127.0.0.1:{FUSEKI_PORT}:3030"),
            "-e".to_owned(),
            "ENABLE_DATA_WRITE=true".to_owned(),
            "-e".to_owned(),
            "ADMIN_PASSWORD=egraph-bench".to_owned(),
            "-e".to_owned(),
            "QUERY_TIMEOUT=900000".to_owned(),
        ];
        let container = Container::start(FUSEKI_CONTAINER, records, &options, FUSEKI_IMAGE, &[])?;
        let base = format!("http://127.0.0.1:{FUSEKI_PORT}/ds");
        let endpoint = Endpoint::new(format!("{base}/sparql"));
        endpoint
            .wait(READY)
            .map_err(|e| Error::Http(format!("{e}; {}", container.logs())))?;
        let version = container.exec(&["sh", "-c", "echo jena-fuseki $FUSEKI_VERSION"])?;
        Ok(Self {
            container,
            endpoint,
            base: format!("{base}/data"),
            version,
        })
    }
}

impl Triplestore for FusekiStore {
    fn version(&self) -> String {
        self.version.clone()
    }

    fn load(&mut self, triples: Vec<Triple>) -> Result<()> {
        self.replace(GraphName::NamedNode(NamedNode::new_unchecked(DATA_GRAPH)), triples)
    }

    /// The Graph Store protocol's `PUT` is a replace of that graph alone: what `DROP SILENT GRAPH` then load would do,
    /// in one request.
    fn replace(&mut self, graph: GraphName, triples: Vec<Triple>) -> Result<()> {
        let url = match &graph {
            GraphName::NamedNode(name) => format!("{}?graph={}", self.base, name.as_str()),
            _ => format!("{}?default", self.base),
        };
        self.endpoint.put_ntriples(&url, ntriples(&triples)?)
    }

    fn select(&self, statement: &str) -> Result<Vec<Row>> {
        self.endpoint.select(statement)
    }

    fn rss_kb(&self) -> u64 {
        self.container.memory_kb()
    }
}
