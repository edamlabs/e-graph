//! `redundancy/duplicate-block`: a run of tokens two places of the code share. Opt-in: without `duplicates` in the
//! configuration it does not run, and nothing is tokenized. The tokens and the detection are jscpd 5.4.3's own
//! (`cpd-tokenizer`, `cpd-core`, pinned to the versions its lockfile resolved), weak mode, as Archify runs it
//! (`evaluate/rules/redundancy/jscpd.mjs` @ 694919b8); what is ported is the glue of `cpd-finder`, which walks, reads and
//! pools the files. Each occurrence is named by its file, the function it sits in and the digest of its text, so an
//! id survives an edit above it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::fmt::Write;
use std::path::Path;

use cpd_core::detect::{PathFilters, PreparedSource, detect_prepared};
use cpd_core::models::{CpdClone, Fragment};
use cpd_tokenizer::formats::get_format_by_extension;
use cpd_tokenizer::tokenizer::{Mode, TokenizeOptions, tokenize_to_detection};
use kernel::model::graph::Severity;
use rayon::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::bank::rules::{
    Code, DUPLICATES_GO, DUPLICATES_JAVA, DUPLICATES_PYTHON, DUPLICATES_RUST, DUPLICATES_SCRIPT, TITLE_AND,
    TITLE_DUPLICATE, VENDORED,
};
use crate::facts::Dialect;
use crate::model::Model;
use crate::rules::config::Duplicates;
use crate::rules::{Finding, Subject};

/// The stack of the pool that tokenizes and detects: a parser recurses once per level of nesting, and jscpd gives its
/// own the same room for the same reason.
const STACK: usize = 64 * 1024 * 1024;

/// One range of one file that a clone covers, and what names it.
struct Occurrence {
    file: usize,
    start: usize,
    end: usize,
    line: u32,
    end_line: u32,
    /// The smallest function whose lines hold the range.
    symbol: Option<String>,
    hash: String,
    identity: String,
}

/// One finding per pair of occurrences that jscpd reports as a clone.
pub struct Duplicate<'c>(pub &'c Duplicates);

fn duplicate_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// Lines as jscpd counts a file: its newlines, and one more for a last line without one.
fn duplicate_lines(text: &str) -> usize {
    text.bytes().filter(|&byte| byte == b'\n').count() + usize::from(!text.is_empty() && !text.ends_with('\n'))
}

impl Duplicate<'_> {
    /// The extensions of the files a dialect offers the rule.
    fn run_extensions(dialect: Option<Dialect>) -> &'static [&'static str] {
        match dialect {
            Some(Dialect::Python) => DUPLICATES_PYTHON,
            Some(Dialect::Script) => DUPLICATES_SCRIPT,
            Some(Dialect::Java) => DUPLICATES_JAVA,
            Some(Dialect::Go) => DUPLICATES_GO,
            Some(Dialect::Rust) => DUPLICATES_RUST,
            Some(Dialect::Include) | None => &[],
        }
    }

    /// A file as detection reads it: its tokens hashed, when it is a candidate and long enough to hold a match.
    fn run_prepare(&self, model: &Model<'_>, at: usize) -> Option<PreparedSource> {
        let source = &model.files()[at].0;
        let extension = Path::new(&source.path).extension().and_then(OsStr::to_str)?;
        let vendored = source
            .path
            .split('/')
            .rev()
            .skip(1)
            .any(|part| VENDORED.contains(&part));
        let text = source.text.as_str();
        let read = Self::run_extensions(model.dialect(at)).contains(&extension.to_lowercase().as_str())
            && !vendored
            && text.len() <= self.0.max_file_bytes
            && duplicate_lines(text) >= self.0.min_lines;
        let format = get_format_by_extension(extension).filter(|_| read)?;
        let mut options = TokenizeOptions::new(Mode::Weak);
        options.ignore_identifiers = self.0.consistent;
        let tokens = tokenize_to_detection(format, text, &options);
        (tokens.len() >= self.0.min_tokens).then_some(())?;
        let mut prepared = PreparedSource::from_detection_tokens(source.path.clone(), format.to_owned(), &tokens);
        self.0.consistent.then(|| prepared.track_renames(&tokens));
        Some(prepared)
    }

    /// The clones of the files, pool by pool: a source is compared with the sources of its own format only.
    fn run_clones(&self, model: &Model<'_>) -> Vec<CpdClone> {
        let work = || {
            let pools = (0..model.files().len())
                .into_par_iter()
                .filter_map(|at| self.run_prepare(model, at))
                .collect::<Vec<_>>()
                .into_iter()
                .fold(BTreeMap::<String, Vec<PreparedSource>>::new(), |mut pools, source| {
                    pools.entry(source.format.clone()).or_default().push(source);
                    pools
                });
            let pools = pools
                .into_values()
                .map(|mut sources| {
                    sources.sort_unstable_by(|a, b| a.id.cmp(&b.id));
                    sources
                })
                .collect();
            detect_prepared(pools, self.0.min_tokens, self.0.min_lines, &PathFilters::default())
        };
        match rayon::ThreadPoolBuilder::new().stack_size(STACK).build() {
            Ok(pool) => pool.install(work),
            Err(_) => work(),
        }
    }

    /// The occurrence a fragment is, among those already met: the file, the byte range and the lines it covers.
    fn run_occurrence(
        model: &Model<'_>,
        files: &HashMap<&str, usize>,
        fragment: &Fragment,
        met: &mut BTreeMap<(usize, usize, usize), usize>,
        all: &mut Vec<Occurrence>,
    ) -> Option<usize> {
        let file = *files.get(fragment.source_id.as_str())?;
        let (start, end) = (fragment.start.offset as usize, fragment.end.offset as usize);
        let entry = &model.files()[file];
        let hash = duplicate_hex(entry.0.text.get(start..end).filter(|_| start < end)?.as_bytes());
        let (line, end_line) = (fragment.start.line, fragment.end.line);
        let symbol = entry
            .1
            .functions
            .iter()
            .filter(|function| function.line <= line && function.end >= end_line)
            .min_by_key(|function| function.end - function.line)
            .map(|function| function.name.clone());
        Some(*met.entry((file, start, end)).or_insert_with(|| {
            all.push(Occurrence {
                file,
                start,
                end,
                line,
                end_line,
                symbol,
                hash,
                identity: String::new(),
            });
            all.len() - 1
        }))
    }

    /// What each occurrence is: its file, its function and its text, and which of those alike it is, in file order.
    fn run_identify(model: &Model<'_>, all: &mut [Occurrence]) {
        let mut alike: BTreeMap<(usize, Option<&str>, &str), Vec<usize>> = BTreeMap::new();
        all.iter().enumerate().for_each(|(at, found)| {
            alike
                .entry((found.file, found.symbol.as_deref(), found.hash.as_str()))
                .or_default()
                .push(at);
        });
        let identities = alike
            .into_values()
            .flat_map(|mut group| {
                group.sort_by_key(|&at| (all[at].start, all[at].end));
                let key = json!([
                    model.files()[all[group[0]].file].0.path,
                    all[group[0]].symbol,
                    all[group[0]].hash
                ])
                .to_string();
                let count = group.len();
                group
                    .into_iter()
                    .enumerate()
                    .map(|(index, at)| (at, duplicate_hex(json!([key, index, count]).to_string().as_bytes())))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        for (at, identity) in identities {
            all[at].identity = identity;
        }
    }

    fn run_location(model: &Model<'_>, found: &Occurrence) -> Value {
        let path = &model.files()[found.file].0.path;
        found.symbol.as_ref().map_or_else(
            || json!({ "file": path, "line": found.line, "endLine": found.end_line }),
            |symbol| json!({ "file": path, "line": found.line, "endLine": found.end_line, "symbol": symbol }),
        )
    }

    /// Its findings over a model.
    #[must_use]
    pub fn run(&self, model: &Model<'_>) -> Vec<Finding> {
        let files = model
            .files()
            .iter()
            .enumerate()
            .map(|(at, entry)| (entry.0.path.as_str(), at))
            .collect::<HashMap<_, _>>();
        let mut met = BTreeMap::new();
        let mut all = Vec::new();
        let pairs = self
            .run_clones(model)
            .into_iter()
            .filter_map(|clone| {
                let a = Self::run_occurrence(model, &files, &clone.fragment_a, &mut met, &mut all)?;
                let b = Self::run_occurrence(model, &files, &clone.fragment_b, &mut met, &mut all)?;
                Some((clone, [a, b]))
            })
            .collect::<Vec<_>>();
        Self::run_identify(model, &mut all);
        let mut seen = BTreeSet::new();
        pairs
            .into_iter()
            .map(|(clone, mut pair)| {
                pair.sort_by(|&a, &b| all[a].identity.cmp(&all[b].identity));
                (clone, pair)
            })
            .filter(|(_, pair)| seen.insert(pair.map(|at| all[at].identity.clone())))
            .map(|(clone, pair)| {
                let at = |side: usize| {
                    format!(
                        "{}:{}",
                        model.files()[all[pair[side]].file].0.path,
                        all[pair[side]].line
                    )
                };
                let paths = pair
                    .iter()
                    .map(|&at| model.files()[all[at].file].0.path.clone())
                    .collect::<BTreeSet<_>>();
                Finding {
                    code: Code::Duplicate,
                    severity: Severity::Warning,
                    title: format!(
                        "{}{TITLE_DUPLICATE}{}{TITLE_AND}{} ({})",
                        clone.token_count,
                        at(0),
                        at(1),
                        clone.kind.as_str()
                    ),
                    nodes: paths.iter().map(|path| Model::file_id(path)).collect(),
                    edges: Vec::new(),
                    props: Some(json!({
                        "kind": clone.kind.as_str(),
                        "tokens": clone.token_count,
                        "lines": clone.matched_lines(),
                        "locations": pair.map(|at| Self::run_location(model, &all[at])),
                    })),
                    subject: Subject::Duplicate {
                        files: paths.into_iter().collect(),
                        identities: pair.map(|at| all[at].identity.clone()).to_vec(),
                    },
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
