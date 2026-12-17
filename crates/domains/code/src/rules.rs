//! The domain's findings: Archify's six (`evaluate/**` @ 694919b8) as signals, with its ids, titles and nodes. Each
//! family is one file; the module graph they share is built once; the graph algorithms are the core's.

pub mod boundary;
pub mod complexity;
pub mod concentration;
pub mod config;
pub mod cycles;
pub mod duplicate;
pub mod hub;
pub mod leak;

use std::collections::{BTreeMap, HashSet};

use egraph_core::algo::Digraph;
use egraph_core::model::graph::{Severity, Signal};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::bank::rules::{ANCHOR_DIR, ANCHOR_FILE, Code, ID_DIGITS, REPEAT};
use crate::facts::Dialect;
use crate::model::{Model, Module, Tie};
use crate::rules::config::Settings;

/// What a finding is about: what orders it among the findings, and what its id is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Function {
        file: String,
        name: String,
        line: u32,
        end: u32,
    },
    /// Files in path order.
    Files(Vec<String>),
    /// Modules as `(id, anchor)`, in id order.
    Modules(Vec<(String, String)>),
    Module(String, String),
    File(String),
    /// Two configured layers, the first importing the second against a rule.
    Boundary {
        from: String,
        to: String,
    },
    /// Two occurrences of one block: the files they sit in, and what names each (see `rules::duplicate`).
    Duplicate {
        files: Vec<String>,
        identities: Vec<String>,
    },
}

impl Subject {
    /// The subject as Archify writes it, which orders findings of one code.
    #[must_use]
    pub fn written(&self) -> String {
        match self {
            Self::Function { file, name, line, end } => {
                json!({ "file": file, "function": name, "line": line, "endLine": end })
            }
            Self::Files(files) => json!({ "files": files }),
            Self::Modules(modules) => json!({ "modules": modules.iter().map(|(id, _)| id).collect::<Vec<_>>() }),
            Self::Module(id, _) => json!({ "module": id }),
            Self::File(file) => json!({ "file": file }),
            Self::Boundary { from, to } => json!({ "boundary": { "from": from, "to": to } }),
            Self::Duplicate { files, identities } => json!({ "files": files, "locations": identities }),
        }
        .to_string()
    }

    /// What the subject is, apart from where it sits: files by path, a function by file and name, modules by their
    /// grouping path, so an id survives an edit above it and a rename of a slug.
    fn identity(&self) -> Value {
        match self {
            Self::Function { file, name, .. } => json!({ "file": file, "function": name }),
            Self::Files(files) => json!({ "files": files }),
            Self::Modules(modules) => {
                let mut anchors = modules.iter().map(|(_, anchor)| anchor).collect::<Vec<_>>();
                anchors.sort();
                json!({ "modules": anchors })
            }
            Self::Module(_, anchor) => json!({ "module": anchor }),
            Self::File(file) => json!({ "file": file }),
            Self::Boundary { from, to } => json!({ "boundary": { "from": from, "to": to } }),
            Self::Duplicate { identities, .. } => {
                let mut sorted = identities.clone();
                sorted.sort();
                json!({ "locations": sorted })
            }
        }
    }
}

/// One finding, before it has an id.
#[derive(Debug, Clone)]
pub struct Finding {
    pub code: Code,
    pub severity: Severity,
    pub title: String,
    pub subject: Subject,
    pub nodes: Vec<String>,
    pub edges: Vec<[String; 2]>,
    /// What the finding measured, when the signal carries it.
    pub props: Option<Value>,
}

/// What the rules of a dialect do: how its cycles are graded and whether its entry points are judged.
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    pub files: Grade,
    pub modules: Grade,
    pub leaks: bool,
}

/// How a dialect's cycles are graded: by what loads when, or all alike.
#[derive(Debug, Clone, Copy)]
pub enum Grade {
    /// A cycle that closes at load time is an error, one that closes only later or behind a branch a warning.
    Eager,
    /// Imports say nothing about load order: every cycle is this severity.
    Structural(Severity),
}

impl Policy {
    /// The policy of a dialect.
    #[must_use]
    pub const fn of(dialect: Dialect) -> Self {
        match dialect {
            Dialect::Python | Dialect::Script | Dialect::Go => Self {
                files: Grade::Eager,
                modules: Grade::Eager,
                leaks: true,
            },
            Dialect::Java => Self {
                files: Grade::Structural(Severity::Warning),
                modules: Grade::Structural(Severity::Error),
                leaks: false,
            },
            Dialect::Rust => Self {
                files: Grade::Structural(Severity::Info),
                modules: Grade::Structural(Severity::Info),
                leaks: true,
            },
            Dialect::Include => Self {
                files: Grade::Structural(Severity::Warning),
                modules: Grade::Structural(Severity::Warning),
                leaks: false,
            },
        }
    }
}

/// The model as the rules read it: the module graph, built once.
pub struct Scene<'m, 'h> {
    pub model: &'m Model<'h>,
    pub modules: Vec<(&'m str, &'m Module<'h>)>,
    /// How each module is named in an id.
    pub anchors: Vec<String>,
    /// The dialect of each module: its first file's.
    pub dialects: Vec<Option<Dialect>>,
    /// What the imports from one module to another say together.
    pub edges: BTreeMap<(usize, usize), Tie>,
    pub graph: Digraph,
}

impl<'m, 'h> Scene<'m, 'h> {
    /// The scene of a model.
    #[must_use]
    pub fn of(model: &'m Model<'h>) -> Self {
        let modules = model.modules().collect::<Vec<_>>();
        let anchors = modules
            .iter()
            .map(|(_, module)| match module.name.as_str() {
                "" => format!("{ANCHOR_FILE}{}", module.label),
                name => format!("{ANCHOR_DIR}{name}"),
            })
            .collect();
        let firsts = modules
            .iter()
            .scan(0, |at, (_, module)| {
                let first = *at;
                *at += module.files.len();
                Some(first)
            })
            .collect::<Vec<_>>();
        let homes = model.homes();
        let edges = model
            .ties()
            .iter()
            .filter(|&(&(from, to), _)| homes[from] != homes[to])
            .fold(BTreeMap::new(), |mut edges: BTreeMap<_, Tie>, (&(from, to), &tie)| {
                edges
                    .entry((homes[from], homes[to]))
                    .and_modify(|known| *known = known.join(tie))
                    .or_insert(tie);
                edges
            });
        Self {
            model,
            graph: Digraph::new(modules.len(), edges.keys().copied()),
            dialects: firsts.iter().map(|&first| model.dialect(first)).collect(),
            modules,
            anchors,
            edges,
        }
    }

    /// The `(id, anchor)` of a module, as a subject names it.
    #[must_use]
    pub fn named(&self, module: usize) -> (String, String) {
        (self.modules[module].0.to_owned(), self.anchors[module].clone())
    }
}

/// A family of findings.
pub trait Rule: Sync {
    /// Its findings over the scene.
    fn run(&self, scene: &Scene<'_, '_>) -> Vec<Finding>;
}

/// Every rule, the order Archify runs them in.
static RULES: &[&dyn Rule] = &[
    &cycles::ImportCycle,
    &cycles::Cycle,
    &hub::Hub,
    &concentration::Concentration,
    &leak::Leak,
    &complexity::Complexity,
];

fn id_digest(code: Code, text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let hex = digest.iter().take(ID_DIGITS / 2).map(|byte| format!("{byte:02x}"));
    format!("{}-{}", code.prefix(), hex.collect::<String>())
}

/// The signals of a model, ordered by code then subject, each with the id of what it is about: the digest of its
/// code and identity, the next repeat when the same finding comes twice. The opt-in rules run when configured.
#[must_use]
pub fn of(model: &Model<'_>, settings: &Settings) -> Vec<Signal> {
    let scene = Scene::of(model);
    let configured = settings
        .boundaries
        .as_ref()
        .map(|boundaries| boundary::Boundary(boundaries).run(model))
        .into_iter()
        .chain(
            settings
                .duplicates
                .as_ref()
                .map(|duplicates| duplicate::Duplicate(duplicates).run(model)),
        )
        .flatten();
    let mut findings = RULES
        .iter()
        .flat_map(|rule| rule.run(&scene))
        .chain(configured)
        .map(|finding| (finding.subject.written(), finding))
        .collect::<Vec<_>>();
    findings.sort_by(|(a, x), (b, y)| (x.code.name(), a).cmp(&(y.code.name(), b)));
    let mut taken = HashSet::new();
    findings
        .into_iter()
        .map(|(_, finding)| {
            let identity = json!([finding.code.name(), finding.subject.identity()]).to_string();
            let id = std::iter::once(identity.clone())
                .chain((2..=u32::MAX).map(|n| format!("{identity}{REPEAT}{n}")))
                .map(|text| id_digest(finding.code, &text))
                .find(|id| taken.insert(id.clone()))
                .unwrap_or_default();
            Signal {
                id,
                kind: finding.code.name().to_owned(),
                severity: finding.severity,
                message: Some(finding.title),
                nodes: finding.nodes,
                edges: finding.edges,
                props: finding.props,
            }
        })
        .collect()
}
