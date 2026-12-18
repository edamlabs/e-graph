//! Memory as the kernel and the container runtime report it: no unsafe, no extra dependency.

use std::fs;

/// Peak resident set of this process in kB (`VmHWM`), 0 when `/proc` has none.
#[must_use]
pub fn peak_rss_kb() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:")?.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(0)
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
