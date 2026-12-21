//! The ingest race: one engine, one load path, one graph, timed end to end and checked by what the engine holds.
//!
//! Servers are throwaway containers of the pinned images on ports of the 45xxx family, one per run, so the peak memory
//! a container reports is that run's and nothing before it. The embedded engine is a fresh database in this process,
//! whose high-water mark is reset first. Container start-up is outside the timers; what the load needs and the
//! engine's own path implies (staging the files, the offline import, starting the server on its result, the
//! constraint) is inside, one named step each.

use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::ValueEnum;
use cypher::bank::docker::{self, PORTS};
use cypher::ingest::counts::Counts;
use cypher::ingest::flat;
use cypher::ingest::native;
use cypher::ingest::native::docker::Container;
use cypher::mapping::Mapping;
use cypher::memory;
use cypher::model::{Dialect, Engine};
use cypher::provider::Provider;
use kernel::model::graph::Graph;
use port::scope::Scope;
use serde::Serialize;

use crate::error::{Error, Result};

const READY_ATTEMPTS: u32 = 240;
const READY_EVERY: Duration = Duration::from_secs(1);
const LOADAVG: &str = "/proc/loadavg";

/// The path a graph takes into the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Load {
    /// Today's driver: statements over Bolt in batches, or the embedded engine's own bulk copy.
    Bolt,
    /// The engine's own importer: `neo4j-admin database import full`, `LOAD CSV`, `COPY`.
    Native,
}

impl Load {
    /// The name a result carries.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bolt => "bolt",
            Self::Native => "native",
        }
    }
}

/// One named part of a load, in milliseconds.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub name: &'static str,
    pub ms: f64,
}

/// How an import was checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verified {
    /// The count of every label and type is the document's.
    Counts,
    /// The graph read back is the document's, node for node and edge for edge.
    Equal,
}

/// What one run measured.
#[derive(Debug, Clone, Serialize)]
pub struct Measured {
    pub total_ms: f64,
    pub steps: Vec<Step>,
    /// A server's peak since it started, the importer's included; the embedded engine's, this process's high-water mark.
    pub peak_kb: Option<u64>,
    /// The embedded engine's: the process's resident set before the engine started (the graph it was handed).
    pub baseline_kb: Option<u64>,
    /// This process's own memory across the load (the servers' figures above do not include it): Bolt's parameters
    /// and the staged files are made here.
    pub client: Client,
    pub verified: Verified,
    pub load_average: String,
}

/// This process's memory around a load, in kB.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Client {
    /// The resident set before the load: the graph it was handed.
    pub baseline_kb: Option<u64>,
    /// The high-water resident set since then.
    pub peak_kb: Option<u64>,
}

impl Client {
    /// Forgets the high-water mark and reads the level the load starts from.
    pub(crate) fn begin() -> Self {
        memory::reset();
        Self {
            baseline_kb: memory::resident(),
            peak_kb: None,
        }
    }

    /// The same, with the peak read now.
    pub(crate) fn end(self) -> Self {
        Self {
            peak_kb: memory::high_water(),
            ..self
        }
    }
}

/// Steps timed one after the other.
#[derive(Default)]
pub(crate) struct Clock(pub(crate) Vec<Step>);

impl Clock {
    async fn step<T, E: Into<Error>>(
        &mut self,
        name: &'static str,
        work: impl Future<Output = std::result::Result<T, E>>,
    ) -> Result<T> {
        let started = Instant::now();
        let done = work.await.map_err(Into::into)?;
        self.0.push(Step {
            name,
            ms: started.elapsed().as_secs_f64() * 1000.0,
        });
        Ok(done)
    }

    pub(crate) fn total(&self) -> f64 {
        self.0.iter().map(|step| step.ms).sum()
    }
}

/// A graph, the scope it is imported under, and where the run keeps its files.
pub struct Race<'a> {
    pub graph: &'a Graph,
    pub scope: Scope,
    pub work: &'a Path,
    pub threads: usize,
    /// Read the whole graph back and compare it, not only count it.
    pub full: bool,
}

fn free_port() -> Result<u16> {
    PORTS
        .clone()
        .find(|port| TcpListener::bind(("127.0.0.1", *port)).is_ok())
        .ok_or_else(|| Error::Docker("no free port in the 45xxx range of the throwaway servers".to_owned()))
}

pub(crate) fn load_average() -> String {
    fs::read_to_string(LOADAVG).map_or_else(
        |_| String::new(),
        |text| text.split_whitespace().take(3).collect::<Vec<_>>().join(" "),
    )
}

fn name(engine: Engine, load: Load) -> String {
    format!(
        "egraph-bench-import-{engine}-{load}-{}",
        std::process::id(),
        load = load.name()
    )
}

fn fresh(dir: &Path) -> Result<PathBuf> {
    drop(fs::remove_dir_all(dir));
    fs::create_dir_all(dir)?;
    Ok(dir.to_path_buf())
}

impl Race<'_> {
    fn mapping(&self) -> Mapping {
        Mapping {
            scope: Some(self.scope.clone()),
            ..Mapping::default()
        }
    }

    fn owner(&self) -> Result<String> {
        let held = fs::metadata(self.work)?;
        Ok(format!("{}:{}", held.uid(), held.gid()))
    }

    /// A driver connected to a throwaway server, once it answers.
    async fn connect(&self, engine: Engine, port: u16) -> Result<Provider> {
        let uri = format!("127.0.0.1:{port}");
        let mut failure = Error::Docker("the server never answered".to_owned());
        for _ in 0..READY_ATTEMPTS {
            match Provider::open_at(engine, Some(&uri), None, Dialect::Cypher, self.threads, self.mapping()).await {
                Ok(provider) => return Ok(provider),
                Err(error) => failure = error.into(),
            }
            tokio::time::sleep(READY_EVERY).await;
        }
        Err(failure)
    }

    /// The import checked against what the document holds.
    async fn verify(&self, provider: &Provider) -> Result<Verified> {
        let expected = Counts::of(&self.mapping(), self.graph)?;
        let held = provider.counts(&expected).await?;
        (held == expected)
            .then_some(())
            .ok_or_else(|| Error::Shape(format!("the engine holds {held:?}, the document {expected:?}")))?;
        if !self.full {
            return Ok(Verified::Counts);
        }
        (provider.read().await? == flat::canon(self.graph)?)
            .then_some(Verified::Equal)
            .ok_or_else(|| Error::Shape("the graph read back is not the document".to_owned()))
    }

    /// One run of an engine over one path.
    ///
    /// # Errors
    /// The engine, docker or the files refuse, or what the engine holds afterwards is not the document.
    pub async fn run(&self, engine: Engine, load: Load) -> Result<Measured> {
        let work = fresh(&self.work.join(format!("{engine}-{}", load.name())))?;
        let measured = match (engine, load) {
            (Engine::Ladybug, _) => self.ladybug().await,
            (Engine::Neo4j, Load::Bolt) => self.neo4j_bolt(&work).await,
            (Engine::Neo4j, Load::Native) => self.neo4j_native(&work).await,
            (Engine::Memgraph, Load::Bolt) => self.memgraph_bolt().await,
            (Engine::Memgraph, Load::Native) => self.memgraph_native(&work).await,
        };
        drop(fs::remove_dir_all(&work));
        measured
    }

    async fn ladybug(&self) -> Result<Measured> {
        let client = Client::begin();
        let mut clock = Clock::default();
        let baseline = client.baseline_kb;
        let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, self.threads, self.mapping()).await?;
        clock.step("load", provider.load(self.graph)).await?;
        let peak = memory::high_water();
        let client = client.end();
        let verified = self.verify(&provider).await?;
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

    async fn neo4j_bolt(&self, work: &Path) -> Result<Measured> {
        let (port, owner) = (free_port()?, self.owner()?);
        let (data, logs) = (fresh(&work.join("data"))?, fresh(&work.join("logs"))?);
        let server = Container::start(&docker::neo4j_server(
            &name(Engine::Neo4j, Load::Bolt),
            port,
            &data,
            &logs,
            &owner,
        ))?;
        let provider = self.connect(Engine::Neo4j, port).await?;
        let client = Client::begin();
        let mut clock = Clock::default();
        clock.step("load", provider.load(self.graph)).await?;
        let peak = server.peak_kb();
        let client = client.end();
        let verified = self.verify(&provider).await?;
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

    async fn neo4j_native(&self, work: &Path) -> Result<Measured> {
        let (port, owner) = (free_port()?, self.owner()?);
        let (data, logs, csv) = (
            fresh(&work.join("data"))?,
            fresh(&work.join("logs"))?,
            fresh(&work.join("csv"))?,
        );
        let client = Client::begin();
        let mut clock = Clock::default();
        clock
            .step("stage", async {
                native::neo4j::stage(&self.mapping(), self.graph, &csv)
            })
            .await?;
        let importer = Container::start(&docker::neo4j_import(
            &name(Engine::Neo4j, Load::Native),
            &data,
            &logs,
            &csv,
            &owner,
        ))?;
        let (status, import_peak, logs_tail) = clock.step("import", importer.finish()).await?;
        (status == 0)
            .then_some(())
            .ok_or_else(|| Error::Docker(format!("neo4j-admin import exited {status}: {logs_tail}")))?;
        drop(importer);
        drop(fs::remove_dir_all(&csv));
        let server_name = format!("{}-server", name(Engine::Neo4j, Load::Native));
        let server = Container::start(&docker::neo4j_server(&server_name, port, &data, &logs, &owner))?;
        let provider = clock.step("start", self.connect(Engine::Neo4j, port)).await?;
        let Provider::Neo4j(driver) = &provider else {
            return Err(Error::Shape("a Neo4j connection is not Neo4j".to_owned()));
        };
        clock.step("index", driver.index()).await?;
        let peak = server.peak_kb().max(import_peak);
        let client = client.end();
        let verified = self.verify(&provider).await?;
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

    async fn memgraph_bolt(&self) -> Result<Measured> {
        let port = free_port()?;
        let server = Container::start(&docker::memgraph_server(
            &name(Engine::Memgraph, Load::Bolt),
            port,
            None,
        ))?;
        let provider = self.connect(Engine::Memgraph, port).await?;
        let client = Client::begin();
        let mut clock = Clock::default();
        clock.step("load", provider.load(self.graph)).await?;
        let peak = server.peak_kb();
        let client = client.end();
        let verified = self.verify(&provider).await?;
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

    async fn memgraph_native(&self, work: &Path) -> Result<Measured> {
        let port = free_port()?;
        let csv = fresh(&work.join("csv"))?.canonicalize()?;
        let server = Container::start(&docker::memgraph_server(
            &name(Engine::Memgraph, Load::Native),
            port,
            Some(&csv),
        ))?;
        let provider = self.connect(Engine::Memgraph, port).await?;
        let Provider::Memgraph(driver) = &provider else {
            return Err(Error::Shape("a Memgraph connection is not Memgraph".to_owned()));
        };
        let client = Client::begin();
        let mut clock = Clock::default();
        let staged = clock
            .step("stage", async {
                native::memgraph::stage(&self.mapping(), self.graph, &csv)
            })
            .await?;
        clock.step("load", driver.load_staged(&staged)).await?;
        let peak = server.peak_kb();
        let client = client.end();
        let verified = self.verify(&provider).await?;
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
