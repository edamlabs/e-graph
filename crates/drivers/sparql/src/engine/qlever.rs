//! `QLever` in containers: the data goes through its index builder, then a server answers over the index.
//!
//! `QLever` has no bulk path other than building an index from a file, so `load` is: write N-Triples, build the index
//! (`qlever-index`), start `qlever-server` over it. All three count as load time.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use oxigraph::model::GraphName;

use crate::bank::{QLEVER_BUILDER, QLEVER_CONTAINER, QLEVER_IMAGE, QLEVER_PORT};
use crate::engine::docker::Container;
use crate::engine::http::{Endpoint, nquads};
use crate::error::{Error, Result};
use crate::store::{Row, Triples, Triplestore};

const READY: Duration = Duration::from_secs(120);
const INDEX: &str = "/qlever/qlever-index";
const SERVER: &str = "/qlever/qlever-server";
const INTERNAL_PORT: u16 = 7001;

/// A `QLever` index and server of this driver's own, removed when dropped.
///
/// `QLever` has no update: an index is built from files. A graph replaced alone is therefore a file of its own, and the
/// index is rebuilt from the files of every graph (and from the bench's `graph.nt`, while it is the default graph).
pub struct QleverStore {
    work: PathBuf,
    records: PathBuf,
    server: Option<(Container, Endpoint, String)>,
    /// Whether the default graph is the bench's `graph.nt`.
    flat: bool,
    /// One N-Quads file per graph replaced alone, by graph name; the default graph under the empty name.
    graphs: BTreeMap<String, PathBuf>,
    /// The index builder's peak memory in kB: its container is gone by the time the server answers.
    build_peak_kb: Option<u64>,
}

impl QleverStore {
    /// A store that will keep its files under `work` and record its container in `records`.
    ///
    /// # Errors
    /// `work` could not be created.
    pub fn open(work: &Path, records: &Path) -> Result<Self> {
        fs::create_dir_all(work)?;
        Ok(Self {
            work: work.canonicalize()?,
            records: records.to_path_buf(),
            server: None,
            flat: false,
            graphs: BTreeMap::new(),
            build_peak_kb: None,
        })
    }

    /// The larger peak of the index builder and the server, kB.
    #[must_use]
    pub fn peak_kb(&self) -> Option<u64> {
        self.build_peak_kb
            .max(self.server.as_ref().and_then(|(container, _, _)| container.peak_kb()))
    }

    fn run_options(&self) -> Result<Vec<String>> {
        let owner = fs::metadata(&self.work)?;
        Ok(vec![
            "-u".to_owned(),
            format!("{}:{}", owner.uid(), owner.gid()),
            "-v".to_owned(),
            format!("{}:/data", self.work.display()),
            "-w".to_owned(),
            "/data".to_owned(),
        ])
    }
}

impl Triplestore for QleverStore {
    fn version(&self) -> String {
        self.server
            .as_ref()
            .map_or_else(|| "qlever".to_owned(), |(_, _, version)| version.clone())
    }

    fn load(&mut self, triples: Triples<'_>) -> Result<()> {
        self.server = None;
        self.flat = true;
        self.graphs.clear();
        Self::write(&self.work.join("graph.nt"), triples, &GraphName::DefaultGraph)?;
        self.start("graph.nt", "nt")
    }

    fn replace(&mut self, graph: GraphName, triples: Triples<'_>) -> Result<()> {
        self.server = None;
        // ### The default graph replaced alone is no longer the bench's `graph.nt`.
        self.flat &= matches!(graph, GraphName::NamedNode(_));
        let name = match &graph {
            GraphName::NamedNode(name) => name.as_str().to_owned(),
            _ => String::new(),
        };
        let file = self.work.join(format!("graph-{}.nq", self.graphs.len()));
        let file = self.graphs.entry(name).or_insert(file).clone();
        Self::write(&file, triples, &graph)?;
        let mut all = BufWriter::new(File::create(self.work.join("all.nq"))?);
        self.flat
            .then(|| self.work.join("graph.nt"))
            .iter()
            .chain(self.graphs.values())
            .try_for_each(|part| io::copy(&mut File::open(part)?, &mut all).map(drop))?;
        all.flush()?;
        self.start("all.nq", "nq")
    }

    fn select(&self, statement: &str) -> Result<Vec<Row>> {
        self.server
            .as_ref()
            .ok_or_else(|| Error::Sparql("QLever has no index yet: load first".into()))?
            .1
            .select(statement)
    }

    fn rss_kb(&self) -> u64 {
        self.server
            .as_ref()
            .map_or(0, |(container, _, _)| container.memory_kb())
    }
}

impl QleverStore {
    /// `triples` of `graph` written to `path` as they are pulled.
    fn write(path: &Path, triples: Triples<'_>, graph: &GraphName) -> Result<()> {
        let mut out = BufWriter::new(File::create(path)?);
        nquads(triples, graph, &mut out)?;
        Ok(out.flush()?)
    }

    /// Builds the index from `file` (in `format`) and starts the server over it.
    fn start(&mut self, file: &str, format: &str) -> Result<()> {
        let options = self.run_options()?;
        let mut builder = options.clone();
        builder.extend(["--entrypoint".to_owned(), INDEX.to_owned()]);
        let mut build = ["-i", "/data/index", "-f"].map(str::to_owned).to_vec();
        build.extend([format!("/data/{file}"), "-F".to_owned(), format.to_owned()]);
        let index = Container::start(QLEVER_BUILDER, &self.records, &builder, QLEVER_IMAGE, &build)?;
        let (status, peak, logs) = index.finish()?;
        self.build_peak_kb = peak;
        (status == 0)
            .then_some(())
            .ok_or_else(|| Error::Docker(format!("qlever-index exited {status}: {logs}")))?;
        let mut serve = options;
        serve.extend(["--entrypoint".to_owned(), SERVER.to_owned()]);
        serve.extend(["-p".to_owned(), format!("127.0.0.1:{QLEVER_PORT}:{INTERNAL_PORT}")]);
        let command = [
            "-i",
            "/data/index",
            "-p",
            "7001",
            "-j",
            "4",
            "-m",
            "8G",
            "-c",
            "2G",
            "-e",
            "1G",
        ]
        .map(str::to_owned);
        let container = Container::start(QLEVER_CONTAINER, &self.records, &serve, QLEVER_IMAGE, &command)?;
        let endpoint = Endpoint::new(format!("http://127.0.0.1:{QLEVER_PORT}/"));
        endpoint
            .wait(READY)
            .map_err(|e| Error::Http(format!("{e}; {}", container.logs())))?;
        let version = container.exec(&[SERVER, "--version"]).map_or_else(
            |_| String::new(),
            |v| format!("qlever {}", v.split_whitespace().last().unwrap_or_default()),
        );
        self.server = Some((container, endpoint, version));
        Ok(())
    }
}
