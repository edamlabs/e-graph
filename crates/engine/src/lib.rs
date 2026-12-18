//! The generic mechanism every domain runs through: walk a source tree, parse in parallel, emit graph and view.
//!
//! It knows no domain. A domain plugs in through [`Domain`]; the graph algorithms stay in `egraph-core`.

pub mod annotator;
pub mod config;
pub mod schedule;
pub mod stdio;
pub mod tuning;

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_core::model::view::View;
use rayon::prelude::*;

use crate::annotator::{Mode, Registry};
use crate::schedule::{Schedule, SourceRun};
use crate::tuning::Tuning;

/// What a domain does with a path of the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// Read it and parse it.
    Parse,
    /// Keep its path only: a marker the domain reads structure from.
    Note,
    /// Ignore it.
    Skip,
}

/// One file of the tree, read.
#[derive(Debug, Clone)]
pub struct Source {
    /// Path from the root, `/`-separated.
    pub path: String,
    pub text: String,
    /// Hex SHA-256 of the bytes read from disk, whatever `text` made of them.
    pub hash: String,
    /// The bytes were not UTF-8: `text` replaced some, so its offsets are not the file's.
    pub lossy: bool,
}

impl Source {
    /// A source whose text is the file's bytes.
    #[must_use]
    pub fn new(path: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            path: path.into(),
            hash: egraph_core::hash::sha256(text.as_bytes()),
            text,
            lossy: false,
        }
    }
}

/// What a run hands the core: the domain's graph and the view that reads it.
#[derive(Debug, Clone)]
pub struct Emit {
    pub graph: Graph,
    pub view: View,
}

/// Everything a domain was given: parsed sources in path order, and the noted files with their text.
#[derive(Debug)]
pub struct Harvest<F> {
    pub title: String,
    pub parsed: Vec<(Source, F)>,
    pub notes: Vec<Source>,
}

/// A domain: which paths it reads, what it extracts from one, and the graph it builds from all.
pub trait Domain: Sync {
    /// What parsing one source yields.
    type Facts: Send;

    /// Whether the walk descends into a directory (path ends without `/`).
    fn enters(&self, dir: &str) -> bool;
    /// What to do with a file.
    fn wants(&self, path: &str) -> Want;
    /// Facts of one source; runs in parallel, so it sees nothing but its source.
    fn parse(&self, source: &Source) -> Self::Facts;
    /// The domain's model, rules and view, as the two documents the core reads.
    fn emit(&self, harvest: Harvest<Self::Facts>) -> Emit;
}

/// A run that could not read its tree.
#[derive(Debug, thiserror::Error)]
#[error("io: {path}: {source}")]
pub struct Error {
    pub path: PathBuf,
    #[source]
    pub source: std::io::Error,
}

fn run_walk<D: Domain>(domain: &D, root: &Path, dir: &str, out: &mut Vec<(String, Want)>) -> Result<(), Error> {
    let at = root.join(dir);
    let fail = |source| Error {
        path: at.clone(),
        source,
    };
    let mut entries = fs::read_dir(&at)
        .map_err(fail)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(fail)?;
    entries.sort_by_key(fs::DirEntry::file_name);
    entries.into_iter().try_for_each(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = [dir, name.as_str()]
            .iter()
            .filter(|part| !part.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("/");
        let kind = entry.file_type().map_err(fail)?;
        match (kind.is_dir(), kind.is_file()) {
            (true, _) if domain.enters(&path) => run_walk(domain, root, &path, out),
            (_, true) => {
                let want = domain.wants(&path);
                (want != Want::Skip).then(|| out.push((path, want)));
                Ok(())
            }
            _ => Ok(()),
        }
    })
}

fn run_read(root: &Path, path: String) -> Result<Source, Error> {
    let at = root.join(&path);
    let bytes = fs::read(&at).map_err(|source| Error { path: at, source })?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(Source {
        path,
        hash: egraph_core::hash::sha256(&bytes),
        lossy: matches!(text, Cow::Owned(_)),
        text: text.into_owned(),
    })
}

/// What the walk and the parse hand back: the harvest, and what each source's side-channel said about it.
type Parsed<D, X> = Result<(Harvest<<D as Domain>::Facts>, Vec<X>), Error>;

/// One sequential walk, parallel read and parse (`beside` runs on each source in the same task), the notes read.
fn run_harvest<D: Domain, X: Send>(domain: &D, root: &Path, beside: &(impl Fn(&Source) -> X + Sync)) -> Parsed<D, X> {
    let mut found = Vec::new();
    run_walk(domain, root, "", &mut found)?;
    let (wanted, marked): (Vec<_>, Vec<_>) = found.into_iter().partition(|(_, want)| *want == Want::Parse);
    let mut parsed = wanted
        .into_par_iter()
        .map(|(path, _)| {
            let source = run_read(root, path)?;
            let facts = domain.parse(&source);
            let side = beside(&source);
            Ok((source, facts, side))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    parsed.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let (parsed, sides): (Vec<_>, Vec<_>) = parsed.into_iter().map(|(s, f, x)| ((s, f), x)).unzip();
    let notes = marked
        .into_iter()
        .map(|(path, _)| run_read(root, path))
        .collect::<Result<Vec<_>, Error>>()?;
    let title = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Ok((Harvest { title, parsed, notes }, sides))
}

/// Run a domain over the tree at `root`: one sequential walk, parallel read and parse, one emit.
///
/// # Errors
/// A directory or file of the tree that cannot be read.
pub fn run<D: Domain>(domain: &D, root: &Path) -> Result<Emit, Error> {
    run_harvest(domain, root, &|_| ()).map(|(harvest, _)| domain.emit(harvest))
}

/// [`run`] with annotators: the source ones read each source beside its parse, the domain emits, then the others run
/// stage by stage over the finished graph and their values are merged into it. Annotators in job mode are left to
/// whoever submits them. An empty registry is [`run`].
///
/// # Errors
/// As [`run`]; an annotator's own failure never is one, it becomes an `annotationErrors` record.
pub fn run_with<D: Domain>(domain: &D, root: &Path, registry: &Registry) -> Result<Emit, Error> {
    run_tuned(domain, root, registry, Tuning::default())
}

/// [`run_with`] spread as `tuning` says: the same bytes whatever it is, only the messages and threads differ.
///
/// # Errors
/// As [`run_with`].
pub fn run_tuned<D: Domain>(domain: &D, root: &Path, registry: &Registry, tuning: Tuning) -> Result<Emit, Error> {
    if registry.is_empty() {
        return run(domain, root);
    }
    let schedule = Schedule::new(registry, Mode::Direct).tuned(tuning);
    let (harvest, sides): (_, Vec<Vec<SourceRun>>) = run_harvest(domain, root, &|source| schedule.source(source))?;
    let asks = schedule.asks();
    let texts: schedule::Texts = harvest
        .parsed
        .iter()
        .filter(|(source, _)| asks && !source.lossy)
        .map(|(source, _)| (source.path.clone(), source.text.clone()))
        .collect();
    let Emit { graph, view } = domain.emit(harvest);
    let graph = Schedule::new(registry, Mode::Direct)
        .tuned(tuning)
        .reading(&texts)
        .run(graph, sides.into_iter().flatten().collect(), &|_| ())?
        .graph;
    Ok(Emit { graph, view })
}
