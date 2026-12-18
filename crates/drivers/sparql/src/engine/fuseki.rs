//! Apache Jena Fuseki in a container: data goes in through the Graph Store protocol, queries through `/ds/sparql`.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use oxigraph::model::{GraphName, NamedNode, Triple};

use crate::bank::{
    DATA_GRAPH, FUSEKI_CONTAINER, FUSEKI_IMAGE, FUSEKI_LOADER, FUSEKI_PORT, LOADER_CLASS, LOADER_CLASSPATH,
};
use crate::engine::docker::Container;
use crate::engine::http::{Endpoint, ntriples};
use crate::error::{Error, Result};
use crate::store::{Row, Triplestore};

const READY: Duration = Duration::from_secs(120);
/// Where the image keeps its TDB dataset.
const DATA: &str = "/data";
const TDB: &str = "/fuseki-base/databases/tdb";

/// What `tdb.tdbloader` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    /// The loader container's peak memory in kB.
    pub peak_kb: Option<u64>,
}

/// Builds the TDB dataset in `tdb` from the N-Quads file `nquads` with the loader the image carries, offline, in a
/// container of its own. The image's assembler declares `tdb:DatasetTDB`, which is TDB1 (`tdb2.tdbloader` builds a TDB2
/// database the server then refuses to open), so the loader is `tdb.tdbloader`. The loader builds a database, and adding to one that exists is not a replace of a graph: a directory
/// that holds anything is refused. The quads name their graphs.
///
/// # Errors
/// `tdb` is not empty, Docker refused, or the loader exited with a failure (its last lines ride in the error).
pub fn load_offline(records: &Path, tdb: &Path, nquads: &Path) -> Result<Loaded> {
    fs::create_dir_all(tdb)?;
    fs::read_dir(tdb)?.next().is_none().then_some(()).ok_or_else(|| {
        Error::Unsupported(format!(
            "{} holds a database already: the loader builds one",
            tdb.display()
        ))
    })?;
    let file = nquads
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| Error::Dataset(format!("{} has no name", nquads.display())))?;
    let owner = fs::metadata(tdb)?;
    let options = [
        "-u".to_owned(),
        format!("{}:0", owner.uid()),
        "-v".to_owned(),
        format!("{}:{TDB}", tdb.canonicalize()?.display()),
        "-v".to_owned(),
        format!(
            "{}:{DATA}:ro",
            nquads.parent().unwrap_or(Path::new(".")).canonicalize()?.display()
        ),
    ];
    let command = [
        "java".to_owned(),
        "-cp".to_owned(),
        LOADER_CLASSPATH.to_owned(),
        LOADER_CLASS.to_owned(),
        format!("--loc={TDB}"),
        format!("{DATA}/{file}"),
    ];
    let container = Container::start(FUSEKI_LOADER, records, &options, FUSEKI_IMAGE, &command)?;
    let (status, peak_kb, logs) = container.finish()?;
    (status == 0)
        .then_some(Loaded { peak_kb })
        .ok_or_else(|| Error::Docker(format!("tdb.tdbloader exited {status}: {logs}")))
}

/// A Fuseki server of this driver's own, removed when dropped.
pub struct FusekiStore {
    container: Container,
    endpoint: Endpoint,
    base: String,
    version: String,
}

impl FusekiStore {
    /// Start the container and wait until it answers. The image serves a TDB1 dataset `ds` with `unionDefaultGraph`,
    /// so the data goes into a named graph that the default graph of every query then unites.
    ///
    /// # Errors
    /// Docker refused or the server did not answer in time (its last log lines ride in the error).
    pub fn open(records: &Path) -> Result<Self> {
        Self::start(records, &[])
    }

    /// [`Self::open`] over a TDB directory [`load_offline`] built, mounted where the image keeps its dataset and run as
    /// the directory's owner, so the files stay the host's.
    ///
    /// # Errors
    /// Docker refused or the server did not answer in time.
    pub fn open_loaded(records: &Path, tdb: &Path) -> Result<Self> {
        Self::start(
            records,
            &[
                "-u".to_owned(),
                format!("{}:0", fs::metadata(tdb)?.uid()),
                "-v".to_owned(),
                format!("{}:{TDB}", tdb.canonicalize()?.display()),
            ],
        )
    }

    /// The peak memory of the server since it started, kB.
    #[must_use]
    pub fn peak_kb(&self) -> Option<u64> {
        self.container.peak_kb()
    }

    fn start(records: &Path, mounts: &[String]) -> Result<Self> {
        let options = [
            "-p".to_owned(),
            format!("127.0.0.1:{FUSEKI_PORT}:3030"),
            "-e".to_owned(),
            "ENABLE_DATA_WRITE=true".to_owned(),
            "-e".to_owned(),
            "ADMIN_PASSWORD=egraph-bench".to_owned(),
            "-e".to_owned(),
            "QUERY_TIMEOUT=900000".to_owned(),
        ]
        .into_iter()
        .chain(mounts.iter().cloned())
        .collect::<Vec<_>>();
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
