//! `egraph` binary: the only place that reads and writes files around the core.

mod jobs;
mod serve;

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand};
use code::rules::config::Settings;
use content::file::FilePort;
use content::resolver::Resolver;
use engine::annotator::Registry;
use engine::config::Config;
use engine::tuning::Tuning;
use filesystem::engine::Filesystem;
use filesystem::facts::Count;
use kernel::error::DoorCode;
use kernel::lookup::Lookup;
use kernel::model::annotation::Document;
use kernel::model::graph::Graph;
use kernel::model::relabel::Relabel;
use kernel::model::view::{Cut, Preload, Strategy, View};
use ontology::engine::Ontology;
use ontology::view::Reading;
use serde::de::DeserializeOwned;

/// Validate and project egraph documents.
#[derive(Debug, Parser)]
#[command(name = "egraph", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check a graph against its view.
    Validate {
        #[arg(long)]
        graph: PathBuf,
        #[arg(long)]
        view: PathBuf,
    },
    /// Write the projection of a graph through its view.
    Project {
        #[arg(long)]
        graph: PathBuf,
        #[arg(long)]
        view: PathBuf,
        #[arg(long)]
        cut: Option<PathBuf>,
        /// A strategy that replaces the view's, as its JSON: `{"type":"flow","relations":["next"]}`.
        #[arg(long, value_parser = strategy)]
        strategy: Option<Strategy>,
        #[arg(long)]
        out: PathBuf,
        /// Print the time of each phase to stderr.
        #[arg(long)]
        timing: bool,
    },
    /// Merge annotation documents into a graph and write the annotated graph.
    Annotate {
        #[arg(long)]
        graph: PathBuf,
        /// An `annotation/0.1` document; repeat for several.
        #[arg(long = "doc", required = true)]
        docs: Vec<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Rename the labels of a graph by a `relabel/0.1` document and write the renamed graph; unused keys go to stderr.
    Relabel {
        graph: PathBuf,
        #[arg(long)]
        rules: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Read a source tree through a domain and write its graph.json and view.json.
    Scan {
        /// The root of the tree: a directory, or one file read as a tree of that file alone.
        root: PathBuf,
        /// The domain that reads it.
        #[arg(long, default_value = "code")]
        domain: Domain,
        #[command(flatten)]
        files: Files,
        /// Code: file extensions to read; all the domain knows when none is given.
        #[arg(long, value_delimiter = ',')]
        language: Vec<String>,
        /// Container levels the view draws before anything is unfolded: 1 is the modules alone.
        #[arg(long, default_value_t = code::bank::FOLD, value_parser = clap::value_parser!(u32).range(1..))]
        depth: u32,
        /// Directory the two documents are written into.
        #[arg(long)]
        out: PathBuf,
        /// Print the time of each phase to stderr.
        #[arg(long)]
        timing: bool,
        /// An `annotators.toml`: direct annotators run in the scan, job annotators are submitted and their ids printed.
        #[arg(long)]
        annotators: Option<PathBuf>,
        /// Where jobs are kept (`<dir>/jobs`); the output directory when absent.
        #[arg(long)]
        jobs: Option<PathBuf>,
        /// Annotation namespaces the view preloads into the projection, `*` for all; the rest load on demand.
        #[arg(long, value_delimiter = ',')]
        preload: Vec<String>,
        /// An analysis configuration in Archify's shape: `boundaries` turns the boundary rule on.
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Answer a graph over HTTP: its projection, and per node or subtree the annotation layers the view leaves out.
    Serve {
        #[arg(long)]
        graph: PathBuf,
        #[arg(long)]
        view: PathBuf,
        /// An `annotation/0.1` document merged before serving; repeat for several.
        #[arg(long = "doc")]
        docs: Vec<PathBuf>,
        /// A strategy that replaces the view's, as its JSON: `{"type":"flow","relations":["next"]}`.
        #[arg(long, value_parser = strategy)]
        strategy: Option<Strategy>,
        #[arg(long, default_value_t = IpAddr::V4(Ipv4Addr::LOCALHOST))]
        host: IpAddr,
        /// `0` takes any free port; the bound address is the first line on stdout.
        #[arg(long, default_value_t = PORT)]
        port: u16,
        /// The directory the nodes' files are read from for `/content`; without it that door answers `no-root`.
        #[arg(long)]
        root: Option<PathBuf>,
        /// An `annotators.toml`: `/annotate` runs its annotators, and its `[tuning]` sizes what the door runs inline.
        #[arg(long)]
        annotators: Option<PathBuf>,
        /// Where async asks keep their jobs (`<dir>/jobs`); without it they answer `no-jobs`.
        #[arg(long)]
        jobs: Option<PathBuf>,
    },
    /// Submit, poll, fetch and cancel annotator jobs.
    #[command(subcommand)]
    Jobs(jobs::Jobs),
}

/// Where `egraph serve` listens unless told otherwise: the 45xxx family, beside the viewer's 45175.
const PORT: u16 = 45176;

/// The domains this binary was built with: the composition root's registry.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
enum Domain {
    Code,
    Filesystem,
    Ontology,
}

/// What the filesystem domain is asked by `scan`.
#[derive(Debug, clap::Args)]
struct Files {
    /// Filesystem: walk hidden entries (a name starting with `.`) too.
    #[arg(long)]
    hidden: bool,
    /// Filesystem: leave out what `.gitignore`, `.ignore` and `.git/info/exclude` exclude.
    #[arg(long)]
    ignores: bool,
    /// Filesystem: how tokens are counted, `estimate` (bytes/3) or `o200k` (exact).
    #[arg(long, default_value = "estimate")]
    tokens: Count,
    /// Ontology: classes nested in their primary superclass (`containment`) or ordered by every one (`layers`).
    #[arg(long, default_value = "containment")]
    reading: Reading,
    /// Ontology: classify each file with its imports by the OWL 2 DL reasoner and signal the classes it proves empty;
    /// what it finds is kept in `<out>/reason.json`, and a closure of unchanged files is not classified again.
    #[arg(long)]
    reason: bool,
}

impl Files {
    fn domain(&self) -> Filesystem {
        Filesystem::default()
            .with_hidden(self.hidden)
            .with_ignores(self.ignores)
            .with_count(self.tokens)
    }

    #[cfg(feature = "reason")]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the build without `reason` refuses; one signature for both"
    )]
    fn ontology(&self, out: &Path) -> Result<Ontology, Failure> {
        Ok(Ontology::default()
            .with_reading(self.reading)
            .with_reason(self.reason)
            .with_cache(self.reason.then(|| out.join(ontology::bank::CACHE_FILE))))
    }

    #[cfg(not(feature = "reason"))]
    fn ontology(&self, _out: &Path) -> Result<Ontology, Failure> {
        (!self.reason)
            .then(|| Ontology::default().with_reading(self.reading))
            .ok_or_else(|| Failure(DoorCode::Reason.as_str(), UNREASONED.to_owned()))
    }
}

/// Why `--reason` is refused by a build without the OWL 2 DL reasoner.
#[cfg(not(feature = "reason"))]
const UNREASONED: &str = "this egraph was built without the `reason` feature: rebuild with `--features reason`";

/// A failure as printed: stable code, then message.
pub struct Failure(&'static str, String);

/// Phase durations, printed to stderr under `--timing`.
struct Clock(Instant);

impl Clock {
    fn lap(&mut self, enabled: bool, phase: &str) {
        let now = Instant::now();
        if enabled {
            eprintln!("{phase:<10}{:>9.1} ms", now.duration_since(self.0).as_secs_f64() * 1e3);
        }
        self.0 = now;
    }
}

fn read<T: DeserializeOwned>(path: &Path, clock: &mut Clock, timing: bool) -> Result<T, Failure> {
    let bytes = fs::read(path).map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {e}", path.display())))?;
    clock.lap(timing, "read");
    let value = serde_json::from_slice(&bytes)
        .map_err(|e| Failure(DoorCode::Parse.as_str(), format!("{}: {e}", path.display())));
    clock.lap(timing, "parse");
    value
}

/// The projection as pretty JSON and a newline, streamed to `out` (no 100 MB intermediate buffer).
fn write<T: serde::Serialize>(projection: &T, out: &Path) -> Result<(), Failure> {
    let io = |e: &dyn std::fmt::Display| Failure(DoorCode::Io.as_str(), format!("{}: {e}", out.display()));
    let mut file = BufWriter::new(File::create(out).map_err(|e| io(&e))?);
    serde_json::to_writer_pretty(&mut file, projection).map_err(|e| {
        if e.is_io() {
            io(&e)
        } else {
            Failure(DoorCode::Serialize.as_str(), e.to_string())
        }
    })?;
    file.write_all(b"\n").and_then(|()| file.flush()).map_err(|e| io(&e))
}

/// What a scan was asked: the tree, how to read it, where to write, and which annotators to plug in.
struct Scan<'a> {
    domain: Domain,
    root: &'a Path,
    files: Filesystem,
    terms: Ontology,
    language: &'a [String],
    depth: u32,
    out: &'a Path,
    timing: bool,
    annotators: Option<&'a Path>,
    jobs: Option<&'a Path>,
    preload: &'a [String],
    config: Option<&'a Path>,
}

fn scan(job: &Scan<'_>) -> Result<(), Failure> {
    let mut clock = Clock(Instant::now());
    let loaded = job
        .annotators
        .map(|path| Config::load(path).map(|config| config.registry()))
        .transpose()
        .map_err(|e| Failure(DoorCode::Annotators.as_str(), e.to_string()))?;
    let registry = loaded.as_ref().map(|l| &l.registry);
    let settings = job
        .config
        .map(|path| {
            fs::read_to_string(path)
                .map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {e}", path.display())))
                .and_then(|text| Settings::parse(&text).map_err(|e| Failure(DoorCode::Config.as_str(), e.to_string())))
        })
        .transpose()?
        .unwrap_or_default();
    let tuning = loaded.as_ref().map_or_else(Default::default, |l| l.tuning);
    let mut emit = match job.domain {
        Domain::Code => scan_run(
            &code::engine::Code::of(job.language)
                .with_depth(job.depth)
                .with_settings(settings),
            job.root,
            registry,
            tuning,
        ),
        Domain::Filesystem => scan_run(&job.files, job.root, registry, tuning),
        Domain::Ontology => scan_run(&job.terms, job.root, registry, tuning),
    }?;
    clock.lap(job.timing, "scan");
    emit.view.annotations = (!job.preload.is_empty()).then(|| Preload {
        preload: job.preload.to_vec(),
    });
    fs::create_dir_all(job.out).map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {e}", job.out.display())))?;
    let graph = job.out.join("graph.json");
    write(&emit.graph, &graph)?;
    write(&emit.view, &job.out.join("view.json"))?;
    clock.lap(job.timing, "write");
    loaded.iter().try_for_each(|l| {
        let root = fs::canonicalize(job.root)
            .map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {e}", job.root.display())))?;
        let aim = ::jobs::state::Aim {
            root: Some(root),
            ..::jobs::state::Aim::default()
        };
        jobs::submit(job.jobs.unwrap_or(job.out), &graph, l, &aim).map(drop)
    })
}

/// The tree at `root` through `domain`, with the annotators of `registry` when given.
fn scan_run<D: engine::Domain>(
    domain: &D,
    root: &Path,
    registry: Option<&Registry>,
    tuning: Tuning,
) -> Result<engine::Emit, Failure> {
    match registry {
        None => engine::run(domain, root),
        Some(registry) => engine::run_tuned(domain, root, registry, tuning),
    }
    .map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {}", e.path.display(), e.source)))
}

/// A `--strategy` argument read by the view contract.
fn strategy(text: &str) -> Result<Strategy, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// The view, drawn by the strategy asked when one was.
fn chosen(view: View, strategy: Option<Strategy>) -> View {
    match strategy {
        Some(strategy) => View { strategy, ..view },
        None => view,
    }
}

/// What a door was asked: the graph and its view, the documents merged into it, and what it may run on demand.
struct Serve<'a> {
    graph: &'a Path,
    view: &'a Path,
    strategy: Option<Strategy>,
    docs: &'a [PathBuf],
    address: SocketAddr,
    root: Option<&'a Path>,
    annotators: Option<&'a Path>,
    jobs: Option<PathBuf>,
}

fn serve(door: &Serve<'_>) -> Result<(), Failure> {
    let core = |e: kernel::error::Error| Failure(e.code.as_str(), e.message);
    let mut clock = Clock(Instant::now());
    let graph = read::<Graph>(door.graph, &mut clock, false)?;
    let view = chosen(read::<View>(door.view, &mut clock, false)?, door.strategy.clone());
    let docs = door
        .docs
        .iter()
        .map(|path| read::<Document>(path, &mut clock, false))
        .collect::<Result<Vec<_>, _>>()?;
    let graph = kernel::merge(graph, &docs).map_err(core)?;
    let projection = kernel::project(&graph, &view, &Cut::default()).map_err(core)?;
    let mut bytes =
        serde_json::to_vec_pretty(&projection).map_err(|e| Failure(DoorCode::Serialize.as_str(), e.to_string()))?;
    bytes.push(b'\n');
    let lookup = Lookup::build(graph, &view).map_err(core)?;
    let resolver = door
        .root
        .map(|root| {
            FilePort::rooted(root)
                .map(|port| Resolver::new().with(content::bank::FILE, port))
                .map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {e}", root.display())))
        })
        .transpose()?;
    let loaded = door
        .annotators
        .map(|path| Config::load(path).map(|config| config.registry()))
        .transpose()
        .map_err(|e| Failure(DoorCode::Annotators.as_str(), e.to_string()))?;
    let root = door
        .root
        .map(|root| {
            fs::canonicalize(root).map_err(|e| Failure(DoorCode::Io.as_str(), format!("{}: {e}", root.display())))
        })
        .transpose()?;
    let work = serve::Work::open(
        loaded,
        door.jobs.clone(),
        root,
        lookup.graph(),
        door.graph,
        !docs.is_empty(),
    )?;
    serve::run(lookup, bytes, resolver, work, door.address)
}

fn run(command: Command) -> Result<(), Failure> {
    let core = |e: kernel::error::Error| Failure(e.code.as_str(), e.message);
    let mut clock = Clock(Instant::now());
    match command {
        Command::Validate { graph, view } => kernel::validate(
            &read::<Graph>(&graph, &mut clock, false)?,
            &read::<View>(&view, &mut clock, false)?,
        )
        .map_err(core),
        Command::Annotate { graph, docs, out } => {
            let graph = read::<Graph>(&graph, &mut clock, false)?;
            let docs = docs
                .iter()
                .map(|path| read::<Document>(path, &mut clock, false))
                .collect::<Result<Vec<_>, _>>()?;
            write(&kernel::merge(graph, &docs).map_err(core)?, &out)
        }
        Command::Relabel { graph, rules, out } => {
            let graph = read::<Graph>(&graph, &mut clock, false)?;
            let rules = read::<Relabel>(&rules, &mut clock, false)?;
            let done = kernel::relabel(graph, &rules).map_err(core)?;
            done.unused
                .nodes
                .iter()
                .for_each(|label| eprintln!("unused node label: {label}"));
            done.unused
                .edges
                .iter()
                .for_each(|label| eprintln!("unused edge label: {label}"));
            write(&done.graph, &out)
        }
        Command::Scan {
            root,
            domain,
            files,
            language,
            depth,
            out,
            timing,
            annotators,
            jobs,
            preload,
            config,
        } => scan(&Scan {
            domain,
            root: &root,
            files: files.domain(),
            terms: files.ontology(&out)?,
            language: &language,
            depth,
            out: &out,
            timing,
            annotators: annotators.as_deref(),
            jobs: jobs.as_deref(),
            preload: &preload,
            config: config.as_deref(),
        }),
        Command::Jobs(command) => command.run(),
        Command::Serve {
            graph,
            view,
            docs,
            strategy,
            host,
            port,
            root,
            annotators,
            jobs,
        } => serve(&Serve {
            graph: &graph,
            view: &view,
            strategy,
            docs: &docs,
            address: SocketAddr::new(host, port),
            root: root.as_deref(),
            annotators: annotators.as_deref(),
            jobs,
        }),
        Command::Project {
            graph,
            view,
            cut,
            strategy,
            out,
            timing,
        } => {
            let cut = cut
                .as_deref()
                .map(|path| read::<Cut>(path, &mut clock, false))
                .transpose()?
                .unwrap_or_default();
            let graph = read::<Graph>(&graph, &mut clock, timing)?;
            let view = chosen(read::<View>(&view, &mut clock, false)?, strategy);
            let projection = kernel::project(&graph, &view, &cut).map_err(core)?;
            clock.lap(timing, "core");
            let written = write(&projection, &out);
            clock.lap(timing, "write");
            written
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(code, message)) => {
            eprintln!("{code}: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
