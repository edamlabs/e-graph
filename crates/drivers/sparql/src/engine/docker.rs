//! A container this driver started: killed by its id when the guard drops, its id recorded for `make sparql-down`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use crate::engine::resource;
use crate::error::{Error, Result};

/// How often a running container's peak memory is read.
const SAMPLE: Duration = Duration::from_millis(250);

/// Run `docker` with `args`; its trimmed stdout, or its stderr as the error.
///
/// # Errors
/// Docker is absent, or exits non-zero.
pub fn docker<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Result<String> {
    let out = Command::new("docker")
        .args(args)
        .output()
        .map_err(|e| Error::Docker(format!("docker: {e}")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(Error::Docker(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }
}

/// A running container, removed by id on drop.
#[derive(Debug)]
pub struct Container {
    id: String,
    record: PathBuf,
}

impl Container {
    /// Start `image` detached under `name` (any stale container of that name goes first: the names are this driver's
    /// own), with `options` before the image and `command` after it. The id is written to `<records>/<name>.cid`.
    ///
    /// # Errors
    /// Docker refused, or the record could not be written.
    pub fn start(name: &str, records: &Path, options: &[String], image: &str, command: &[String]) -> Result<Self> {
        drop(docker(&["rm", "-f", name]));
        let mut args = vec!["run".to_owned(), "-d".to_owned(), "--name".to_owned(), name.to_owned()];
        args.extend_from_slice(options);
        args.push(image.to_owned());
        args.extend_from_slice(command);
        let id = docker(&args)?;
        fs::create_dir_all(records)?;
        let record = records.join(format!("{name}.cid"));
        fs::write(&record, &id)?;
        Ok(Self { id, record })
    }

    /// Run `args` inside the container and return its stdout.
    ///
    /// # Errors
    /// Docker refused or the command failed.
    pub fn exec(&self, args: &[&str]) -> Result<String> {
        let mut full = vec!["exec", self.id.as_str()];
        full.extend_from_slice(args);
        docker(&full)
    }

    /// Whether the container still runs.
    #[must_use]
    pub fn running(&self) -> bool {
        docker(&["inspect", "--format", "{{.State.Running}}", self.id.as_str()]).is_ok_and(|state| state == "true")
    }

    /// Waits for the container to stop: its exit status, its peak memory in kB as the cgroup last reported it while it
    /// ran (the cgroup goes with the container), and the last lines it wrote.
    ///
    /// # Errors
    /// Docker does not answer.
    pub fn finish(&self) -> Result<(i64, Option<u64>, String)> {
        let mut peak = resource::cgroup_peak_kb(&self.id);
        while self.running() {
            sleep(SAMPLE);
            peak = resource::cgroup_peak_kb(&self.id).or(peak);
        }
        let status = docker(&["inspect", "--format", "{{.State.ExitCode}}", self.id.as_str()])?
            .parse()
            .map_err(|_| Error::Docker("an exit code that is not a number".into()))?;
        Ok((status, peak, self.logs()))
    }

    /// The peak memory of the container since it started, kB.
    #[must_use]
    pub fn peak_kb(&self) -> Option<u64> {
        resource::cgroup_peak_kb(&self.id)
    }

    /// Memory the container uses, kB (0 when `docker stats` does not answer).
    #[must_use]
    pub fn memory_kb(&self) -> u64 {
        docker(&["stats", "--no-stream", "--format", "{{.MemUsage}}", self.id.as_str()])
            .map_or(0, |stats| resource::usage_kb(&stats))
    }

    /// The last lines the container wrote, for an error message.
    #[must_use]
    pub fn logs(&self) -> String {
        docker(&["logs", "--tail", "20", self.id.as_str()]).unwrap_or_default()
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        drop(docker(&["rm", "-f", self.id.as_str()]));
        drop(fs::remove_file(&self.record));
    }
}
