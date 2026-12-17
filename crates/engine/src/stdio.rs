//! The out-of-process binding: an annotator is a command that speaks JSON lines on stdin and stdout, in any language.
//!
//! `{"op":"manifest"}` answers the manifest; `{"op":"run","scope":…,"inputs":[…]}` answers `{"patches":[…]}` or
//! `{"error":…}`. One process per annotator, asked one message at a time; a message is a batch, never one node. A
//! crash, a closed pipe or a silence past the timeout kills the process by its own handle and fails the annotator
//! for good, with the same failure for every later call, so what a run records never depends on thread timing.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::annotator::{Annotator, DEADLINE, Failure, Input, Manifest, Mode, Patch, Put, Scope};

/// How one stdio annotator is started: the command, and what `annotators.toml` may override of its manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub command: Vec<String>,
    /// Overrides the manifest's mode: the same probe can run in the scan or as a job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    /// How long it may stay silent before it is killed; thirty seconds when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

impl Spec {
    /// The time one message may take.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout_ms.map_or(DEADLINE, Duration::from_millis)
    }
}

#[derive(Serialize)]
struct Ask {
    op: &'static str,
}

#[derive(Serialize)]
struct Run<'a, 'b> {
    op: &'static str,
    scope: Scope,
    inputs: &'a [Input<'b>],
}

#[derive(Deserialize)]
struct Reply {
    patches: Option<Vec<Put>>,
    error: Option<String>,
}

struct Io {
    stdin: ChildStdin,
    lines: Receiver<Result<String, String>>,
    /// Set once the process failed: every later call gets this same failure.
    dead: Option<Failure>,
}

/// The running process behind an annotator.
struct Process {
    timeout: Duration,
    io: Mutex<Io>,
    child: Mutex<Child>,
}

/// An annotator in another process.
pub struct StdioAnnotator {
    manifest: Manifest,
    process: Process,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Process {
    /// Start the command with its three pipes and a thread that turns its output into lines.
    fn start(spec: &Spec) -> Result<Self, Failure> {
        let (program, args) = spec
            .command
            .split_first()
            .ok_or_else(|| Failure::error("an annotator needs a command"))?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Failure::error(format!("cannot start `{program}`: {e}")))?;
        let (stdin, stdout) = child
            .stdin
            .take()
            .zip(child.stdout.take())
            .ok_or_else(|| Failure::error("no pipes to the annotator"))?;
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            BufReader::new(stdout)
                .lines()
                .map(|line| line.map_err(|e| e.to_string()))
                .try_for_each(|line| sender.send(line))
        });
        Ok(Self {
            timeout: spec.timeout(),
            io: Mutex::new(Io {
                stdin,
                lines,
                dead: None,
            }),
            child: Mutex::new(child),
        })
    }

    /// Kill the process by its own handle and reap it.
    fn kill(&self) {
        let mut child = lock(&self.child);
        let _ = child.kill();
        let _ = child.wait();
    }

    /// One message out, one line back; the process is killed and the annotator failed for good if it cannot answer.
    fn call(&self, message: &impl Serialize) -> Result<String, Failure> {
        let mut line = serde_json::to_vec(message).map_err(|e| Failure::error(format!("cannot encode: {e}")))?;
        line.push(b'\n');
        let mut io = lock(&self.io);
        if let Some(failure) = &io.dead {
            return Err(failure.clone());
        }
        let sent = io.stdin.write_all(&line).and_then(|()| io.stdin.flush());
        let failure = match sent {
            Err(_) => Failure::error("the annotator closed its input"),
            Ok(()) => match io.lines.recv_timeout(self.timeout) {
                Ok(Ok(answer)) => return Ok(answer),
                Ok(Err(e)) => Failure::error(format!("unreadable answer: {e}")),
                Err(RecvTimeoutError::Timeout) => {
                    Failure::timeout(format!("no answer within {} ms: killed", self.timeout.as_millis()))
                }
                Err(RecvTimeoutError::Disconnected) => Failure::error("the annotator exited without answering"),
            },
        };
        io.dead = Some(failure.clone());
        drop(io);
        self.kill();
        Err(failure)
    }
}

impl StdioAnnotator {
    /// Start the command and ask its manifest.
    ///
    /// # Errors
    /// The command cannot start, dies, stays silent past its timeout, or answers something that is not a manifest.
    pub fn spawn(spec: &Spec) -> Result<Self, Failure> {
        let process = Process::start(spec)?;
        let asked = process.call(&Ask { op: "manifest" })?;
        let manifest: Manifest =
            serde_json::from_str(&asked).map_err(|e| Failure::error(format!("its manifest is not one: {e}")))?;
        Ok(Self {
            manifest: Manifest {
                mode: spec.mode.unwrap_or(manifest.mode),
                ..manifest
            },
            process,
        })
    }

    /// The process id, for whoever must prove it is gone.
    #[must_use]
    pub fn pid(&self) -> u32 {
        lock(&self.process.child).id()
    }
}

impl Annotator for StdioAnnotator {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn run(&self, input: &Input<'_>) -> Result<Patch, Failure> {
        self.run_batch(std::slice::from_ref(input))
    }

    fn run_batch(&self, inputs: &[Input<'_>]) -> Result<Patch, Failure> {
        let answer = self.process.call(&Run {
            op: "run",
            scope: self.manifest.scope,
            inputs,
        })?;
        let reply: Reply =
            serde_json::from_str(&answer).map_err(|e| Failure::error(format!("its answer is not one: {e}")))?;
        match (reply.error, reply.patches) {
            (Some(message), _) => Err(Failure::error(message)),
            (None, Some(patches)) => Ok(patches),
            (None, None) => Err(Failure::error("its answer has neither patches nor error")),
        }
    }

    fn stop(&self) {
        self.process.kill();
    }
}

impl Drop for StdioAnnotator {
    fn drop(&mut self) {
        self.process.kill();
    }
}
