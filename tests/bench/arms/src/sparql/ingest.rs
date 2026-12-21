//! The ingest race of the SPARQL family: one engine, one load path, one graph, timed end to end and checked by what the
//! store holds.
//!
//! Every path starts from the same stream, `rdf::triples`, the graph as triples made as they are pulled (no step of its
//! own: it is inside the load or the serialize that pulls it); what follows is the path's own. Oxigraph is
//! in this process, so its memory is the process's high-water mark since the run began; the servers are containers
//! of the pinned images, started before the timers when the load goes into a running server, and inside them when the
//! load builds the database the server then opens. The steps, the memory and the result are the Cypher race's
//! ([`crate::ingest`]).

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use clap::ValueEnum;
use cypher::memory;
use kernel::model::graph::Graph;
use port::scope::Scope;
use sparql::bank::Engine;
use sparql::engine::fuseki::{FusekiStore, load_offline};
use sparql::engine::http::nquads;
use sparql::engine::memory::MemoryStore;
use sparql::engine::qlever::QleverStore;
use sparql::error::{Error as SparqlError, Result as SparqlResult};
use sparql::ingest::counts::Counts;
use sparql::ingest::rdf::{self, named_graph};
use sparql::mapping::Mapping;
use sparql::retrieve::decode::decode;
use sparql::store::Triplestore;

use crate::error::Result;
use crate::ingest::{Client, Clock, Measured, Step, Verified, load_average};

const FILE: &str = "graph.nq";

impl Clock {
    /// A step of work that does not wait, timed: the stores answer one call at a time.
    fn time<T>(&mut self, name: &'static str, work: impl FnOnce() -> SparqlResult<T>) -> Result<T> {
        let started = Instant::now();
        let done = work()?;
        self.0.push(Step {
            name,
            ms: started.elapsed().as_secs_f64() * 1000.0,
        });
        Ok(done)
    }
}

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

/// A graph, the scope it is imported under, and where the run keeps its files.
pub struct Race<'a> {
    pub graph: &'a Graph,
    pub scope: Scope,
    pub work: &'a Path,
    /// Read the whole graph back and compare it, not only count it.
    pub full: bool,
}

impl Race<'_> {
    fn mapping(&self) -> Mapping {
        Mapping {
            scope: Some(self.scope.clone()),
            ..Mapping::default()
        }
    }

    /// The graph as N-Quads in `file`, written as the triples are made.
    fn serialize(graph: &Graph, mapping: &Mapping, file: &Path) -> SparqlResult<()> {
        let mut out = BufWriter::new(File::create(file)?);
        nquads(rdf::triples(graph, mapping)?, &named_graph(mapping)?, &mut out)?;
        Ok(out.flush()?)
    }

    fn verify(&self, store: &dyn Triplestore) -> Result<Verified> {
        let expected = Counts::of(self.graph)?;
        let mapping = self.mapping();
        let held = expected.held(store, &mapping)?;
        (held == expected)
            .then_some(())
            .ok_or_else(|| SparqlError::Graph(format!("the store holds {held:?}, the document {expected:?}")))?;
        if !self.full {
            return Ok(Verified::Counts);
        }
        (decode(store, mapping.graph()?.as_deref())? == *self.graph)
            .then_some(Verified::Equal)
            .ok_or_else(|| SparqlError::Graph("the graph read back is not the document".to_owned()).into())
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
            (engine, Load::Insert) => Err(SparqlError::Unsupported(format!(
                "{} has no insert path apart from its bulk one",
                engine.name()
            ))
            .into()),
        };
        drop(fs::remove_dir_all(&work));
        measured
    }

    fn oxigraph(&self, load: Load, work: &Path) -> Result<Measured> {
        let mut clock = Clock::default();
        let client = Client::begin();
        let baseline = client.baseline_kb;
        let mut store = MemoryStore::open()?;
        let (mapping, name) = (self.mapping(), named_graph(&self.mapping())?);
        match load {
            Load::Current => clock.time("load", || store.replace(name, rdf::triples(self.graph, &mapping)?))?,
            Load::Insert => clock.time("load", || store.insert(&name, rdf::triples(self.graph, &mapping)?))?,
            Load::Native => {
                let file = work.join(FILE);
                clock.time("serialize", || Self::serialize(self.graph, &mapping, &file))?;
                clock.time("load", || store.load_file(&name, &file))?;
            }
        }
        let peak = memory::high_water();
        let client = client.end();
        let verified = self.verify(&store)?;
        Ok(Measured {
            total_ms: clock.total(),
            steps: clock.0,
            peak_kb: peak,
            baseline_kb: baseline,
            client,
            verified,
            load_average: load_average(),
        })
    }

    fn fuseki_current(&self, work: &Path) -> Result<Measured> {
        let mut store = FusekiStore::open(&work.join("records"))?;
        let mut clock = Clock::default();
        let (mapping, name) = (self.mapping(), named_graph(&self.mapping())?);
        let client = Client::begin();
        clock.time("load", || store.replace(name, rdf::triples(self.graph, &mapping)?))?;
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
        let mapping = self.mapping();
        let client = Client::begin();
        let file = files.join(FILE);
        clock.time("serialize", || Self::serialize(self.graph, &mapping, &file))?;
        let loaded = clock.time("import", || load_offline(&records, &tdb, &file))?;
        let store = clock.time("start", || FusekiStore::open_loaded(&records, &tdb))?;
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
        let (mapping, name) = (self.mapping(), named_graph(&self.mapping())?);
        let client = Client::begin();
        clock.time("load", || store.replace(name, rdf::triples(self.graph, &mapping)?))?;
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
