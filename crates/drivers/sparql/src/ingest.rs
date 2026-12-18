//! The ingest race of the SPARQL family: one engine, one load path, one graph, timed end to end and checked by what the
//! store holds.
//!
//! Every path starts from the same stream, `rdf::triples`, the graph as triples made as they are pulled (no step of its
//! own: it is inside the load or the serialize that pulls it); what follows is the path's own. Oxigraph is
//! in this process, so its memory is the process's high-water mark since the run began; the servers are containers
//! of the pinned images, started before the timers when the load goes into a running server, and inside them when the
//! load builds the database the server then opens.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use clap::ValueEnum;
use egraph_core::model::graph::Graph;
use egraph_naming::Scope;
use oxigraph::model::{GraphName, NamedNode};
use serde::Serialize;

use crate::bank::Engine;
use crate::counts::Counts;
use crate::engine::fuseki::{FusekiStore, load_offline};
use crate::engine::http::nquads;
use crate::engine::memory::MemoryStore;
use crate::engine::qlever::QleverStore;
use crate::error::{Error, Result};
use crate::mapping::Mapping;
use crate::rdf::{self, decode};
use crate::resource;
use crate::store::Triplestore;

const LOADAVG: &str = "/proc/loadavg";
const FILE: &str = "graph.nq";

/// The path a graph takes into the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Load {
    /// Today's driver: Oxigraph's bulk loader over the triples as they are made, Fuseki's Graph Store `PUT`, `QLever`'s index build.
    Current,
    /// The engine's own file loader: Oxigraph's bulk loader over an N-Quads file, Fuseki's `tdb.tdbloader`; `QLever`'s
    /// index build is its only path and is the same as the current one.
    Native,
    /// Oxigraph only: quads inserted through `Store::extend`, the path that is not the bulk loader.
    Insert,
}

impl Load {
    /// The name a result carries.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Native => "native",
            Self::Insert => "insert",
        }
    }
}

/// One named part of a load, in milliseconds.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub name: &'static str,
    pub ms: f64,
}

/// How a load was checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verified {
    /// The count of every class and predicate, and the totals, are the document's.
    Counts,
    /// The graph read back is the document's, node for node and edge for edge.
    Equal,
}

/// What one run measured.
#[derive(Debug, Clone, Serialize)]
pub struct Measured {
    pub total_ms: f64,
    pub steps: Vec<Step>,
    /// A server's peak since it started, the loader's included; Oxigraph's, this process's high-water mark since the run.
    pub peak_kb: Option<u64>,
    /// Oxigraph's: the process's resident set before the run (the graph it was handed).
    pub baseline_kb: Option<u64>,
    /// This process's own memory across the load (the servers' figures above do not include it).
    pub client: Client,
    pub verified: Verified,
    pub load_average: String,
}

/// This process's memory around a load: the client's, which the servers' own figures do not include.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Client {
    /// The resident set before the load: the graph it was handed.
    pub baseline_kb: u64,
    /// The high-water resident set since then.
    pub peak_kb: u64,
}

impl Client {
    /// Forgets the high-water mark and reads the level the load starts from.
    fn begin() -> Self {
        resource::reset_peak();
        Self {
            baseline_kb: resource::rss_kb(),
            peak_kb: 0,
        }
    }

    /// The same, with the peak read now.
    fn end(self) -> Self {
        Self {
            peak_kb: resource::peak_rss_kb(),
            ..self
        }
    }
}

/// Steps timed one after the other.
#[derive(Default)]
struct Clock(Vec<Step>);

impl Clock {
    fn step<T>(&mut self, name: &'static str, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let started = Instant::now();
        let done = work()?;
        self.0.push(Step {
            name,
            ms: started.elapsed().as_secs_f64() * 1000.0,
        });
        Ok(done)
    }

    fn total(&self) -> f64 {
        self.0.iter().map(|step| step.ms).sum()
    }
}

/// A graph, the scope it is imported under, and where the run keeps its files.
pub struct Race<'a> {
    pub graph: &'a Graph,
    pub scope: Scope,
    pub work: &'a Path,
    /// Read the whole graph back and compare it, not only count it.
    pub full: bool,
}

fn load_average() -> String {
    fs::read_to_string(LOADAVG).map_or_else(
        |_| String::new(),
        |text| text.split_whitespace().take(3).collect::<Vec<_>>().join(" "),
    )
}

impl Race<'_> {
    fn mapping(&self) -> Mapping {
        Mapping {
            scope: Some(self.scope.clone()),
            ..Mapping::default()
        }
    }

    fn name(&self) -> Result<GraphName> {
        let iri = self.mapping().graph()?.ok_or(Error::NoScope)?;
        NamedNode::new(&iri)
            .map(GraphName::NamedNode)
            .map_err(|e| Error::Rdf(format!("{iri}: {e}")))
    }

    /// The graph as N-Quads in `file`, written as the triples are made.
    fn serialize(graph: &Graph, mapping: &Mapping, name: &GraphName, file: &Path) -> Result<()> {
        let mut out = BufWriter::new(File::create(file)?);
        nquads(rdf::triples(graph, mapping)?, name, &mut out)?;
        Ok(out.flush()?)
    }

    fn verify(&self, store: &dyn Triplestore) -> Result<Verified> {
        let expected = Counts::of(self.graph)?;
        let mapping = self.mapping();
        let held = expected.held(store, &mapping)?;
        (held == expected)
            .then_some(())
            .ok_or_else(|| Error::Graph(format!("the store holds {held:?}, the document {expected:?}")))?;
        if !self.full {
            return Ok(Verified::Counts);
        }
        (decode(store, mapping.graph()?.as_deref())? == *self.graph)
            .then_some(Verified::Equal)
            .ok_or_else(|| Error::Graph("the graph read back is not the document".to_owned()))
    }

    /// One run of an engine over one path.
    ///
    /// # Errors
    /// The engine or docker refuses, the path does not exist for the engine, or what the store holds afterwards is not
    /// the document.
    pub fn run(&self, engine: Engine, load: Load) -> Result<Measured> {
        let work = self.work.join(format!("{}-{}", engine.name(), load.name()));
        drop(fs::remove_dir_all(&work));
        fs::create_dir_all(&work)?;
        let measured = match (engine, load) {
            (Engine::Oxigraph, load) => self.oxigraph(load, &work),
            (Engine::Fuseki, Load::Current) => self.fuseki_current(&work),
            (Engine::Fuseki, Load::Native) => self.fuseki_native(&work),
            (Engine::Qlever, Load::Current | Load::Native) => self.qlever(&work),
            (engine, Load::Insert) => Err(Error::Unsupported(format!(
                "{} has no insert path apart from its bulk one",
                engine.name()
            ))),
        };
        drop(fs::remove_dir_all(&work));
        measured
    }

    fn oxigraph(&self, load: Load, work: &Path) -> Result<Measured> {
        let mut clock = Clock::default();
        let client = Client::begin();
        let baseline = client.baseline_kb;
        let mut store = MemoryStore::open()?;
        let (mapping, name) = (self.mapping(), self.name()?);
        match load {
            Load::Current => clock.step("load", || store.replace(name, rdf::triples(self.graph, &mapping)?))?,
            Load::Insert => clock.step("load", || store.insert(&name, rdf::triples(self.graph, &mapping)?))?,
            Load::Native => {
                let file = work.join(FILE);
                clock.step("serialize", || Self::serialize(self.graph, &mapping, &name, &file))?;
                clock.step("load", || store.load_file(&name, &file))?;
            }
        }
        let peak = resource::peak_rss_kb();
        let client = client.end();
        let verified = self.verify(&store)?;
        Ok(Measured {
            total_ms: clock.total(),
            steps: clock.0,
            peak_kb: Some(peak),
            baseline_kb: Some(baseline),
            client,
            verified,
            load_average: load_average(),
        })
    }

    fn fuseki_current(&self, work: &Path) -> Result<Measured> {
        let mut store = FusekiStore::open(&work.join("records"))?;
        let mut clock = Clock::default();
        let (mapping, name) = (self.mapping(), self.name()?);
        let client = Client::begin();
        clock.step("load", || store.replace(name, rdf::triples(self.graph, &mapping)?))?;
        let peak = store.peak_kb();
        let client = client.end();
        let verified = self.verify(&store)?;
        Ok(Measured {
            total_ms: clock.total(),
            steps: clock.0,
            peak_kb: peak,
            baseline_kb: None,
            client,
            verified,
            load_average: load_average(),
        })
    }

    fn fuseki_native(&self, work: &Path) -> Result<Measured> {
        let (records, tdb, files) = (work.join("records"), work.join("tdb"), work.join("files"));
        fs::create_dir_all(&files)?;
        let mut clock = Clock::default();
        let (mapping, name) = (self.mapping(), self.name()?);
        let client = Client::begin();
        let file = files.join(FILE);
        clock.step("serialize", || Self::serialize(self.graph, &mapping, &name, &file))?;
        let loaded = clock.step("import", || load_offline(&records, &tdb, &file))?;
        let store = clock.step("start", || FusekiStore::open_loaded(&records, &tdb))?;
        let peak = store.peak_kb().max(loaded.peak_kb);
        let client = client.end();
        let verified = self.verify(&store)?;
        Ok(Measured {
            total_ms: clock.total(),
            steps: clock.0,
            peak_kb: peak,
            baseline_kb: None,
            client,
            verified,
            load_average: load_average(),
        })
    }

    fn qlever(&self, work: &Path) -> Result<Measured> {
        let mut store = QleverStore::open(&work.join("qlever"), &work.join("records"))?;
        let mut clock = Clock::default();
        let (mapping, name) = (self.mapping(), self.name()?);
        let client = Client::begin();
        clock.step("load", || store.replace(name, rdf::triples(self.graph, &mapping)?))?;
        let peak = store.peak_kb();
        let client = client.end();
        let verified = self.verify(&store)?;
        Ok(Measured {
            total_ms: clock.total(),
            steps: clock.0,
            peak_kb: peak,
            baseline_kb: None,
            client,
            verified,
            load_average: load_average(),
        })
    }
}
