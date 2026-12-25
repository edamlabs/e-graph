//! The generic mechanism every domain runs through: walk a source tree, parse in parallel, emit graph and view.
//!
//! It knows no domain. A domain plugs in through [`Domain`]; the graph algorithms stay in `kernel`.

pub mod annotator;
pub mod config;
pub mod schedule;
pub mod stdio;
pub mod tuning;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ignore::{DirEntry, WalkBuilder, WalkState};
use kernel::model::graph::Graph;
use kernel::model::view::View;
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

/// What a source keeps of its bytes once parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Their text, lossy where not UTF-8: what a domain that reads text later needs.
    Text,
    /// Nothing but their size and digest: the parse saw the bytes, and nobody reads them again.
    Bytes,
}

/// One file of the tree, read.
#[derive(Debug, Clone)]
pub struct Source {
    /// Path from the root, `/`-separated.
    pub path: String,
    /// The text of the bytes, or nothing when the domain reads bytes ([`Reading::Bytes`]).
    pub text: String,
    /// Hex SHA-256 of the bytes read from disk, whatever `text` made of them.
    pub hash: String,
    /// The bytes were not UTF-8: `text` replaced some, so its offsets are not the file's.
    pub lossy: bool,
    /// How many bytes were read.
    pub size: u64,
}

impl Source {
    /// A source whose text is the file's bytes.
    #[must_use]
    pub fn new(path: impl Into<String>, text: impl Into<String>) -> Self {
        let text: String = text.into();
        Self {
            path: path.into(),
            hash: kernel::hash::sha256(text.as_bytes()),
            size: text.len() as u64,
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

/// Everything a domain was given: every directory entered (`""` the root) in depth-first order, parsed sources in
/// path order, and the noted files with their text.
#[derive(Debug)]
pub struct Harvest<F> {
    pub title: String,
    pub dirs: Vec<String>,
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
    /// Whether the walk leaves out what ignore files name (`.gitignore`, `.ignore`, `.git/info/exclude`, in the tree
    /// and its parents; never the user's global excludes, so a tree yields the same graph on every machine).
    fn ignores(&self) -> bool {
        false
    }
    /// What a parsed source keeps of its bytes.
    fn reads(&self) -> Reading {
        Reading::Text
    }
    /// Facts of one source and its raw bytes; runs in parallel, so it sees nothing but its source.
    fn parse(&self, source: &Source, bytes: &[u8]) -> Self::Facts;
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

/// The most threads a walk takes: more only buy memory (`.ergon/reports/filesystem/bench`).
const WALKERS: usize = 8;

/// Every directory and wanted file under the walk so far, and the first error met.
#[derive(Default)]
struct Walked {
    dirs: Vec<String>,
    files: Vec<(String, Want)>,
    error: Option<Error>,
}

fn run_walk_path(root: &Path, at: &Path) -> String {
    at.strip_prefix(root)
        .unwrap_or(at)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn run_walk_visit<D: Domain>(
    domain: &D,
    root: &Path,
    walked: &Mutex<Walked>,
    entry: Result<DirEntry, ignore::Error>,
) -> WalkState {
    let entry = match entry {
        Ok(entry) => entry,
        Err(error) => {
            let source = error.into_io_error().unwrap_or_else(|| std::io::Error::other("walk"));
            let mut walked = walked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            walked.error.get_or_insert(Error {
                path: root.to_path_buf(),
                source,
            });
            return WalkState::Quit;
        }
    };
    let path = run_walk_path(root, entry.path());
    let kind = entry.file_type();
    let (dir, file) = kind.map_or((false, false), |k| (k.is_dir(), k.is_file()));
    let mut walked = walked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match (dir, file) {
        (true, _) if path.is_empty() || domain.enters(&path) => {
            walked.dirs.push(path);
            WalkState::Continue
        }
        (true, _) => WalkState::Skip,
        (_, true) => {
            let want = domain.wants(&path);
            (want != Want::Skip).then(|| walked.files.push((path, want)));
            WalkState::Continue
        }
        _ => WalkState::Continue,
    }
}

/// The tree under `root` as the domain enters it, on as many threads as the pool has (up to [`WALKERS`]), in
/// depth-first order whatever the threads: a directory before what it holds, siblings by name. Symbolic links are
/// not followed.
fn run_walk<D: Domain>(domain: &D, root: &Path) -> Result<Walked, Error> {
    let mut builder = WalkBuilder::new(root);
    builder
        .standard_filters(false)
        .follow_links(false)
        .threads(rayon::current_num_threads().min(WALKERS));
    if domain.ignores() {
        builder
            .git_ignore(true)
            .git_exclude(true)
            .ignore(true)
            .parents(true)
            .require_git(false);
    }
    let walked = Mutex::new(Walked::default());
    match rayon::current_num_threads() {
        0 | 1 => {
            for entry in builder.build() {
                if run_walk_visit(domain, root, &walked, entry) == WalkState::Quit {
                    break;
                }
            }
        }
        _ => builder
            .build_parallel()
            .run(|| Box::new(|entry| run_walk_visit(domain, root, &walked, entry))),
    }
    let mut walked = walked.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(error) = walked.error.take() {
        return Err(error);
    }
    walked.dirs.sort_by(|a, b| a.split('/').cmp(b.split('/')));
    walked.files.sort_by(|a, b| a.0.split('/').cmp(b.0.split('/')));
    Ok(walked)
}

/// A file named as the root: its directory is the tree's base, the file alone is walked, whatever ignore files say of it.
fn run_walk_file<D: Domain>(domain: &D, file: &Path) -> Option<(PathBuf, Walked)> {
    let name = file.file_name()?.to_string_lossy().into_owned();
    let base = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let want = domain.wants(&name);
    let walked = Walked {
        dirs: vec![String::new()],
        files: (want != Want::Skip).then_some((name, want)).into_iter().collect(),
        error: None,
    };
    Some((base, walked))
}

fn run_read(root: &Path, path: String, reading: Reading) -> Result<(Source, Vec<u8>), Error> {
    let at = root.join(&path);
    let bytes = fs::read(&at).map_err(|source| Error { path: at, source })?;
    let lossy = std::str::from_utf8(&bytes).is_err();
    let text = match reading {
        Reading::Text => String::from_utf8_lossy(&bytes).into_owned(),
        Reading::Bytes => String::new(),
    };
    let source = Source {
        path,
        hash: kernel::hash::sha256(&bytes),
        lossy,
        size: bytes.len() as u64,
        text,
    };
    Ok((source, bytes))
}

/// What the walk and the parse hand back: the harvest, and what each source's side-channel said about it.
type Parsed<D, X> = Result<(Harvest<<D as Domain>::Facts>, Vec<X>), Error>;

/// One walk, parallel read and parse (`beside` runs on each source in the same task), the notes read.
fn run_harvest<D: Domain, X: Send>(domain: &D, root: &Path, beside: &(impl Fn(&Source) -> X + Sync)) -> Parsed<D, X> {
    let title = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let (base, Walked { dirs, files, .. }) = match root.is_file().then(|| run_walk_file(domain, root)).flatten() {
        Some(single) => single,
        None => (root.to_path_buf(), run_walk(domain, root)?),
    };
    let root = base.as_path();
    let (wanted, marked): (Vec<_>, Vec<_>) = files.into_iter().partition(|(_, want)| *want == Want::Parse);
    let reading = domain.reads();
    let mut parsed = wanted
        .into_par_iter()
        .map(|(path, _)| {
            let (source, bytes) = run_read(root, path, reading)?;
            let facts = domain.parse(&source, &bytes);
            drop(bytes);
            let side = beside(&source);
            Ok((source, facts, side))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    parsed.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let (parsed, sides): (Vec<_>, Vec<_>) = parsed.into_iter().map(|(s, f, x)| ((s, f), x)).unzip();
    let notes = marked
        .into_iter()
        .map(|(path, _)| run_read(root, path, Reading::Text).map(|(source, _)| source))
        .collect::<Result<Vec<_>, Error>>()?;
    Ok((
        Harvest {
            title,
            dirs,
            parsed,
            notes,
        },
        sides,
    ))
}

/// Run a domain over the tree at `root`: one walk, parallel read and parse, one emit. A file as `root` is a tree of
/// that file alone, titled by its name, read whatever an ignore file beside it says.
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
