//! A job's identity and state: what `state.json` holds and what an SDK polls.

use std::fmt::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use egraph_core::model::annotation::Depth;
use egraph_engine::annotator::{API_VERSION, Cascade, Content, Manifest, Mode, Scope};
use egraph_engine::tuning::Tuning;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// A job's id: the hex SHA-256 of the annotator's manifest, the digest of the graph it reads and its scope; a job
/// over a slice adds the node and the depth, so a whole-graph job keeps the id it always had.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct JobId(String);

impl JobId {
    /// The id of the job that runs `manifest` over the graph whose digest is `digest`.
    #[must_use]
    pub fn of(manifest: &Manifest, digest: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(serde_json::to_vec(manifest).unwrap_or_default());
        hasher.update(b"\n");
        hasher.update(digest.as_bytes());
        hasher.update(b"\n");
        hasher.update(serde_json::to_vec(&manifest.scope).unwrap_or_default());
        Self(Self::hex(&hasher.finalize()))
    }

    /// The id of the job of `spec`: a whole-graph job is `of` its manifest and digest, a slice adds what it names.
    #[must_use]
    pub fn for_spec(spec: &Spec) -> Self {
        let Some(node) = spec.node.as_deref() else {
            return Self::of(&spec.manifest, &spec.digest);
        };
        let mut hasher = Sha256::new();
        hasher.update(Self::of(&spec.manifest, &spec.digest).as_str().as_bytes());
        hasher.update(b"\n");
        hasher.update(node.as_bytes());
        hasher.update(b"\n");
        hasher.update(serde_json::to_vec(&spec.depth.unwrap_or(Depth::Node)).unwrap_or_default());
        Self(Self::hex(&hasher.finalize()))
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
    }

    /// An id as a caller wrote it; whether it names a job is the store's to say.
    #[must_use]
    pub fn named(id: &str) -> Self {
        Self(id.to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a job is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl State {
    /// Nothing more will happen to the job.
    #[must_use]
    pub const fn ended(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// What `status` answers: the state, how far it is, which process works on it, and when.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub id: JobId,
    pub namespace: String,
    pub state: State,
    /// Between 0 and 1.
    pub progress: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub created_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_ms: Option<u64>,
    /// Why it failed, when it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Status {
    /// A job just accepted.
    #[must_use]
    pub fn queued(id: JobId, namespace: &str) -> Self {
        Self {
            id,
            namespace: namespace.to_owned(),
            state: State::Queued,
            progress: 0.0,
            pid: None,
            created_ms: Self::now(),
            started_ms: None,
            finished_ms: None,
            message: None,
        }
    }

    /// Milliseconds since the epoch.
    #[must_use]
    pub fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| u64::try_from(d.as_millis()).ok())
            .unwrap_or_default()
    }

    /// The same job, running.
    #[must_use]
    pub fn running(self, pid: Option<u32>) -> Self {
        Self {
            state: State::Running,
            pid: pid.or(self.pid),
            started_ms: Some(Self::now()),
            ..self
        }
    }

    /// The same job, in an ending state.
    #[must_use]
    pub fn ended(self, state: State, message: Option<String>) -> Self {
        Self {
            state,
            progress: if state == State::Done { 1.0 } else { self.progress },
            finished_ms: Some(Self::now()),
            message,
            ..self
        }
    }
}

/// What a job does: run an annotator, or read the content of the nodes it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Work {
    #[default]
    Annotate,
    Fetch,
}

impl Work {
    #[must_use]
    pub const fn is_annotate(&self) -> bool {
        matches!(self, Self::Annotate)
    }
}

/// What a job is about: a node and how far under it, and where the nodes' files are read from.
#[derive(Debug, Default, Clone)]
pub struct Aim {
    /// The whole graph when absent.
    pub node: Option<String>,
    /// Read only with a `node`: the node alone when absent.
    pub depth: Option<Depth>,
    pub root: Option<PathBuf>,
}

/// What a submit needs to run a job again later, in another process: the graph, what it read, who runs.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub graph: PathBuf,
    pub digest: String,
    /// The annotator's; a job that only reads content carries the fixed [`Spec::FETCH`] manifest, so its id is its own.
    pub manifest: Manifest,
    /// How to start the annotator; absent for a job run in the process that submitted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<egraph_engine::stdio::Spec>,
    /// The node the job is about; the whole graph when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The node alone or everything under it; the node alone when absent. Read only with a `node`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<Depth>,
    /// The directory the graph was scanned from: where the nodes' files are read for content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Work::is_annotate")]
    pub work: Work,
    /// How the run is spread; the bytes it produces do not depend on it.
    #[serde(default)]
    pub tuning: Tuning,
}

impl Spec {
    /// The namespace a content job is listed under.
    pub const FETCH: &'static str = "egraph.content";

    /// The job that annotates the graph at `graph` with `manifest`'s annotator, started as `launch` says.
    #[must_use]
    pub fn annotate(
        graph: PathBuf,
        digest: String,
        manifest: Manifest,
        launch: Option<egraph_engine::stdio::Spec>,
        aim: Aim,
        tuning: Tuning,
    ) -> Self {
        Self {
            graph,
            digest,
            manifest,
            launch,
            depth: aim.node.as_ref().and(aim.depth),
            node: aim.node,
            root: aim.root,
            work: Work::Annotate,
            tuning,
        }
    }

    /// The job that reads the content of the nodes `aim` names, from the graph at `graph`.
    #[must_use]
    pub fn fetch(graph: PathBuf, digest: String, aim: Aim, tuning: Tuning) -> Self {
        let manifest = Manifest {
            namespace: egraph_core::model::annotation::Namespace {
                name: Self::FETCH.to_owned(),
                version: "1".to_owned(),
                provenance: Self::FETCH.to_owned(),
                rollup: std::collections::BTreeMap::new(),
                schema: None,
            },
            scope: Scope::Node,
            mode: Mode::Job,
            stage: 0,
            reads: Vec::new(),
            languages: Vec::new(),
            content: Content::Node,
            cascade: Cascade::None,
            api_version: API_VERSION,
        };
        Self {
            work: Work::Fetch,
            ..Self::annotate(graph, digest, manifest, None, aim, tuning)
        }
    }
}
