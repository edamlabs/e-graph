//! Peak memory, where it can be measured: the process's own, or a container's cgroup.

use std::fs;
use std::process::Command;

use crate::bank::server;
use crate::model::Engine;

const STATUS: &str = "/proc/self/status";
const STATUS_PEAK: &str = "VmHWM:";
const CGROUP_PEAKS: [&str; 2] = [
    "/sys/fs/cgroup/system.slice/docker-{id}.scope/memory.peak",
    "/sys/fs/cgroup/docker/{id}/memory.peak",
];

/// The high-water resident set of this process, in kB.
fn own() -> Option<u64> {
    fs::read_to_string(STATUS)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(STATUS_PEAK))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|kb| kb.parse().ok())
}

/// The peak memory of a container since it started, in kB, from its cgroup.
fn container(name: &str) -> Option<u64> {
    let inspected = Command::new("docker")
        .args(["inspect", "--format", "{{.Id}}", name])
        .output()
        .ok()?;
    let id = String::from_utf8(inspected.stdout).ok()?.trim().to_owned();
    CGROUP_PEAKS
        .iter()
        .find_map(|path| fs::read_to_string(path.replace("{id}", &id)).ok())
        .and_then(|bytes| bytes.trim().parse::<u64>().ok())
        .map(|bytes| bytes / 1024)
}

/// Peak memory of an engine in kB, and a note when it is not the engine's alone.
#[must_use]
pub fn peak(engine: Engine) -> (Option<u64>, Option<&'static str>) {
    match engine {
        Engine::Ladybug => (own(), Some("embedded: the arm process's own VmHWM")),
        Engine::Neo4j => (
            container(server::neo4j::CONTAINER),
            Some("container peak since it started, JVM heap included"),
        ),
        Engine::Memgraph => (
            container(server::memgraph::CONTAINER),
            Some("container peak since it started"),
        ),
    }
}
