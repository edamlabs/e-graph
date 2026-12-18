//! A job's identity and state: what `state.json` holds and what an SDK polls.

use std::fmt::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use egraph_core::model::annotation::Depth;
use egraph_engine::annotator::Manifest;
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

/// What a submit needs to run a job again later, in another process: the graph, what it read, who runs.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub graph: PathBuf,
    pub digest: String,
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
}
