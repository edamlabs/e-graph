//! A throwaway container: started detached, removed by its id when the guard drops, never by name.

use std::process::Command;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::memory;

/// How often a running container's peak memory is read.
const SAMPLE: Duration = Duration::from_millis(250);

fn docker<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Result<String> {
    let out = Command::new("docker")
        .args(args)
        .output()
        .map_err(|error| Error::Docker(format!("docker: {error}")))?;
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
}

impl Container {
    /// Starts the container `docker run -d <args>` describes.
    ///
    /// # Errors
    /// Docker refused (a port taken, an image absent).
    pub fn start(args: &[String]) -> Result<Self> {
        docker(args).map(|id| Self { id })
    }

    /// Whether the container still runs.
    #[must_use]
    pub fn running(&self) -> bool {
        docker(&["inspect", "--format", "{{.State.Running}}", &self.id]).is_ok_and(|state| state == "true")
    }

    /// The container's exit status once it has stopped, its peak memory in kB as the cgroup last reported it while
    /// it ran (the cgroup goes with the container: the last reading is the figure), and the last lines it wrote.
    ///
    /// # Errors
    /// Docker does not answer.
    pub async fn finish(&self) -> Result<(i64, Option<u64>, String)> {
        let mut peak = memory::cgroup_peak(&self.id);
        while self.running() {
            tokio::time::sleep(SAMPLE).await;
            peak = memory::cgroup_peak(&self.id).or(peak);
        }
        let status = docker(&["inspect", "--format", "{{.State.ExitCode}}", &self.id])?
            .parse()
            .map_err(|_| Error::Docker("an exit code that is not a number".to_owned()))?;
        Ok((status, peak, self.logs()))
    }

    /// The peak memory of the container since it started, in kB.
    #[must_use]
    pub fn peak_kb(&self) -> Option<u64> {
        memory::cgroup_peak(&self.id)
    }

    /// The last lines the container wrote.
    #[must_use]
    pub fn logs(&self) -> String {
        docker(&["logs", "--tail", "20", &self.id]).unwrap_or_default()
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        drop(docker(&["rm", "-f", &self.id]));
    }
}
