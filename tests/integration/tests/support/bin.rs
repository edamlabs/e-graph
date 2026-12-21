//! The `egraph` binary of the `cli` crate, built once per run under the profile of the test that asks for it.
//!
//! A binary of another package has no `CARGO_BIN_EXE_*` here, so the test builds it itself: the profile is the one of the
//! directory the test executable was built under, the target directory is the one cargo already resolved
//! (`CARGO_TARGET_DIR` included), and the path is the one cargo reports for the artifact.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helper: a binary that cannot be built is the test failing"
)]

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde_json::Value;

static EGRAPH: OnceLock<PathBuf> = OnceLock::new();

/// The built `egraph`, a failed build ending the run with cargo's own message.
pub fn egraph() -> &'static Path {
    EGRAPH.get_or_init(|| build("cli", "egraph"))
}

/// The directory of the profile this test was built under: `<target>/<profile>`, above `deps/` or `build/`.
fn profile_dir() -> PathBuf {
    let exe = env::current_exe().unwrap();
    exe.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "deps" || name == "build"))
        .and_then(Path::parent)
        .expect("a test executable sits below <profile>/deps or <profile>/build")
        .to_path_buf()
}

fn build(package: &str, bin: &str) -> PathBuf {
    let profile = profile_dir()
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap()
        .to_owned();
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.args([
        "build",
        "--quiet",
        "--locked",
        "--message-format=json-render-diagnostics",
        "--package",
        package,
        "--bin",
        bin,
    ]);
    match profile.as_str() {
        "debug" => {}
        "release" => {
            cargo.arg("--release");
        }
        other => {
            cargo.args(["--profile", other]);
        }
    }
    let output = cargo.stderr(Stdio::inherit()).output().unwrap();
    assert!(output.status.success(), "cargo build of {package}/{bin} failed");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
        .expect("cargo reported the built executable")
}
