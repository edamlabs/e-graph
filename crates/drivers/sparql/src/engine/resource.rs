//! Memory as the kernel and the container runtime report it: no unsafe, no extra dependency.

use std::fs;

/// Peak resident set of this process in kB (`VmHWM`), 0 when `/proc` has none.
#[must_use]
pub fn peak_rss_kb() -> u64 {
    status_kb("VmHWM:")
}

/// A `docker stats` memory figure such as `1.5GiB / 62GiB` as kB of the part before the slash; 0 when unreadable.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a memory figure is not negative and far below u64"
)]
pub fn usage_kb(stats: &str) -> u64 {
    let used = stats.split('/').next().unwrap_or_default().trim();
    let split = used.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(used.len());
    let (number, unit) = used.split_at(split);
    let factor = match unit {
        "B" => 1.0 / 1024.0,
        "KiB" | "kB" => 1.0,
        "MiB" | "MB" => 1024.0,
        "GiB" | "GB" => 1024.0 * 1024.0,
        _ => return 0,
    };
    number.parse::<f64>().map_or(0, |n| (n * factor).round() as u64)
}

const CGROUP_PEAKS: [&str; 2] = [
    "/sys/fs/cgroup/system.slice/docker-{id}.scope/memory.peak",
    "/sys/fs/cgroup/docker/{id}/memory.peak",
];

/// The peak memory of a container since it started, in kB, from its cgroup, by its id.
#[must_use]
pub fn cgroup_peak_kb(id: &str) -> Option<u64> {
    CGROUP_PEAKS
        .iter()
        .find_map(|path| fs::read_to_string(path.replace("{id}", id)).ok())
        .and_then(|bytes| bytes.trim().parse::<u64>().ok())
        .map(|bytes| bytes / 1024)
}

/// The resident set of this process now, in kB, 0 when `/proc` has none.
#[must_use]
pub fn rss_kb() -> u64 {
    status_kb("VmRSS:")
}

/// Forgets this process's high-water mark: [`peak_rss_kb`] then reads the peak since now (Linux: a `5` written to
/// `clear_refs`).
pub fn reset_peak() {
    drop(fs::write("/proc/self/clear_refs", "5"));
}

fn status_kb(key: &str) -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(key)?.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(0)
}
