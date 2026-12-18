//! The job store: `<dir>/jobs/<id>/{spec.json, state.json, pid, result.json | content.json}`, plain files, so any process of any
//! language can poll a job another process runs.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use egraph_core::model::annotation::Document;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::state::{JobId, Spec, State, Status};

/// What an annotator job leaves, and what a content job leaves.
const RESULT: &str = "result.json";
const CONTENT: &str = "content.json";

/// How long `cancel` waits for a worker to end by itself before it kills it.
const GRACE: Duration = Duration::from_secs(5);

/// Why a job call failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("io: {0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("json: {0}: {1}")]
    Json(PathBuf, serde_json::Error),
    #[error("no job `{0}`")]
    Unknown(JobId),
    #[error("job `{id}` is {state:?}: it has no result yet")]
    NotReady { id: JobId, state: State },
    #[error("the annotator could not be started: {0}")]
    Launch(String),
    #[error("{0}")]
    Engine(String),
}

/// Whether a process is there, and a signal to one: by pid, never by pattern.
pub struct Process;

impl Process {
    /// Whether a process with this pid exists.
    #[must_use]
    pub fn alive(pid: u32) -> bool {
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(stat) => stat
                .rsplit_once(')')
                .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z')),
            Err(_) => Command::new("kill")
                .args(["-0", &pid.to_string()])
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success()),
        }
    }

    /// Send `signal` (`TERM`, `KILL`) to the process with this pid.
    pub fn signal(pid: u32, signal: &str) {
        let _ = Command::new("kill")
            .args([&format!("-{signal}"), &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// The jobs under one directory.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// The store under `dir`: jobs live in `<dir>/jobs`.
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self { root: dir.join("jobs") }
    }

    fn at(&self, id: &JobId) -> PathBuf {
        self.root.join(id.as_str())
    }

    fn read<T: DeserializeOwned>(path: &Path) -> Result<T, Error> {
        let bytes = fs::read(path).map_err(|e| Error::Io(path.to_owned(), e))?;
        serde_json::from_slice(&bytes).map_err(|e| Error::Json(path.to_owned(), e))
    }

    /// Written whole beside its name and renamed over it: a poller never reads half a file.
    fn put(path: &Path, value: &impl Serialize) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| Error::Json(path.to_owned(), e))?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, bytes)
            .and_then(|()| fs::rename(&temporary, path))
            .map_err(|e| Error::Io(path.to_owned(), e))
    }

    /// Accept a job. The same id again is the same job: nothing is rewritten and the flag says it already existed,
    /// unless it ended `cancelled` or `failed`: asking again is asking to run it again, so it starts over, queued, and
    /// the flag says it is new. A job that is `done` is never run twice.
    ///
    /// # Errors
    /// A directory or file that cannot be written.
    pub fn submit(&self, spec: &Spec) -> Result<(Status, bool), Error> {
        let id = JobId::for_spec(spec);
        let dir = self.at(&id);
        if dir.join("state.json").exists() {
            let status = self.status(&id)?;
            if !matches!(status.state, State::Cancelled | State::Failed) {
                return Ok((status, false));
            }
            ["pid", RESULT, CONTENT].iter().try_for_each(|name| {
                let path = dir.join(name);
                match fs::remove_file(&path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Io(path, e)),
                    _ => Ok(()),
                }
            })?;
            let queued = Status::queued(id, &status.namespace);
            self.write(&queued)?;
            return Ok((queued, true));
        }
        fs::create_dir_all(&dir).map_err(|e| Error::Io(dir.clone(), e))?;
        Self::put(&dir.join("spec.json"), spec)?;
        let status = Status::queued(id, &spec.manifest.namespace.name);
        Self::put(&dir.join("state.json"), &status)?;
        Ok((status, true))
    }

    /// What the job needs to run.
    ///
    /// # Errors
    /// An id that names no job, or a spec that cannot be read.
    pub fn spec(&self, id: &JobId) -> Result<Spec, Error> {
        Self::read(&self.at(id).join("spec.json")).map_err(|e| self.unknown(id, e))
    }

    fn unknown(&self, id: &JobId, error: Error) -> Error {
        match (&error, self.at(id).exists()) {
            (_, false) => Error::Unknown(id.clone()),
            _ => error,
        }
    }

    /// Record that `pid` is the process working on the job.
    ///
    /// # Errors
    /// A file that cannot be written.
    pub fn note(&self, id: &JobId, pid: u32) -> Result<(), Error> {
        let path = self.at(id).join("pid");
        fs::write(&path, pid.to_string()).map_err(|e| Error::Io(path, e))
    }

    /// Replace the job's state.
    ///
    /// # Errors
    /// A file that cannot be written.
    pub fn write(&self, status: &Status) -> Result<(), Error> {
        Self::put(&self.at(&status.id).join("state.json"), status)
    }

    fn load(&self, id: &JobId) -> Result<Status, Error> {
        let mut status: Status = Self::read(&self.at(id).join("state.json")).map_err(|e| self.unknown(id, e))?;
        status.pid = fs::read_to_string(self.at(id).join("pid"))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .or(status.pid);
        Ok(status)
    }

    /// The job's state; a job whose worker is gone without having ended it is failed here, and says so.
    ///
    /// # Errors
    /// An id that names no job, or a state that cannot be read.
    pub fn status(&self, id: &JobId) -> Result<Status, Error> {
        let status = self.load(id)?;
        match (status.state.ended(), status.pid) {
            (false, Some(pid)) if !Process::alive(pid) => {
                let failed = status.ended(State::Failed, Some("its worker died".to_owned()));
                self.write(&failed)?;
                Ok(failed)
            }
            _ => Ok(status),
        }
    }

    /// Keep the document a job produced.
    ///
    /// # Errors
    /// A file that cannot be written.
    pub fn keep(&self, id: &JobId, document: &Document) -> Result<(), Error> {
        Self::put(&self.at(id).join(RESULT), document)
    }

    /// Keep what a content job read: the answer `/content` gives, as it gives it.
    ///
    /// # Errors
    /// A file that cannot be written.
    pub fn keep_content(&self, id: &JobId, content: &Value) -> Result<(), Error> {
        Self::put(&self.at(id).join(CONTENT), content)
    }

    fn ended<T: DeserializeOwned>(&self, id: &JobId, file: &str) -> Result<T, Error> {
        let status = self.status(id)?;
        match status.state {
            State::Done | State::Failed if self.at(id).join(file).exists() => Self::read(&self.at(id).join(file)),
            state => Err(Error::NotReady { id: id.clone(), state }),
        }
    }

    /// The `annotation/0.1` document of a finished job: what `egraph annotate` merges.
    ///
    /// # Errors
    /// An id that names no job, a job that has not ended, or a result that cannot be read.
    pub fn result(&self, id: &JobId) -> Result<Document, Error> {
        self.ended(id, RESULT)
    }

    /// What a finished content job read.
    ///
    /// # Errors
    /// As [`Store::result`].
    pub fn content(&self, id: &JobId) -> Result<Value, Error> {
        self.ended(id, CONTENT)
    }

    /// Cancel a job: its worker is asked to stop and given a few seconds to be gone, then killed; the state ends
    /// `cancelled`, and by then no process of the job is left.
    ///
    /// # Errors
    /// An id that names no job, or a state that cannot be written.
    pub fn cancel(&self, id: &JobId) -> Result<Status, Error> {
        let status = self.load(id)?;
        if let Some(pid) = status.pid.filter(|&pid| !status.state.ended() && Process::alive(pid)) {
            Process::signal(pid, "TERM");
            let until = Instant::now() + GRACE;
            while Instant::now() < until && Process::alive(pid) {
                thread::sleep(Duration::from_millis(10));
            }
            if Process::alive(pid) {
                Process::signal(pid, "KILL");
            }
        }
        let after = self.load(id)?;
        if after.state.ended() {
            return Ok(after);
        }
        let cancelled = after.ended(State::Cancelled, None);
        self.write(&cancelled)?;
        Ok(cancelled)
    }
}
