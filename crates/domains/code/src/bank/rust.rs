//! Rust: the cfg of the reference host (Linux on `x86_64`, as `rustc --print cfg` prints it) and the attribute list
//! Archify reads (`extract/rust/src/main.rs` @ 694919b8: `cfg_meta`, `builtin_attribute`).

/// The manifest every crate carries.
pub const MANIFEST: &str = "Cargo.toml";

/// Default location of the library root, relative to the manifest directory.
pub const LIB: &str = "src/lib.rs";
/// Default location of the binary root named after the package.
pub const MAIN: &str = "src/main.rs";
/// Directory of the auto-discovered binaries.
pub const BIN: &str = "src/bin";
/// File of an auto-discovered binary kept in its own directory.
pub const BIN_MAIN: &str = "main.rs";

/// Module key of a target: manifest, kinds and name.
pub const KEY: &str = "rust:";
/// Module key of a file more than one target reaches.
pub const SHARED: &str = "rust-shared-source:";

/// What `rustc --print cfg` prints, spaces removed; a name alone or `key="value"`.
pub const CFG: &[&str] = &[
    "debug_assertions",
    "overflow_checks",
    "panic=\"unwind\"",
    "target_abi=\"\"",
    "target_arch=\"x86_64\"",
    "target_endian=\"little\"",
    "target_env=\"gnu\"",
    "target_family=\"unix\"",
    "target_feature=\"fxsr\"",
    "target_feature=\"sse\"",
    "target_feature=\"sse2\"",
    "target_feature=\"x87\"",
    "target_has_atomic=\"16\"",
    "target_has_atomic=\"32\"",
    "target_has_atomic=\"64\"",
    "target_has_atomic=\"8\"",
    "target_has_atomic=\"ptr\"",
    "target_os=\"linux\"",
    "target_pointer_width=\"64\"",
    "target_thread_local",
    "target_vendor=\"unknown\"",
    "ub_checks",
    "unix",
];
/// Plain names that are off unless the cfg lists them.
pub const CFG_OFF: &[&str] = &["unix", "windows", "debug_assertions", "proc_macro"];
/// Keys whose value is decided by the cfg alone.
pub const CFG_KEYS: &[&str] = &[
    "target_arch",
    "target_endian",
    "target_env",
    "target_family",
    "target_feature",
    "target_has_atomic",
    "target_os",
    "target_pointer_width",
    "target_vendor",
    "target_abi",
];
/// Attributes whose meaning is known: any other leaves its item's state open.
pub const ATTRIBUTES: &[&str] = &[
    "cfg",
    "cfg_attr",
    "path",
    "doc",
    "inline",
    "cold",
    "deprecated",
    "must_use",
    "allow",
    "warn",
    "deny",
    "forbid",
    "expect",
    "test",
    "bench",
    "ignore",
    "should_panic",
    "repr",
    "derive",
    "non_exhaustive",
    "macro_use",
    "macro_export",
    "no_std",
    "no_main",
    "no_mangle",
    "export_name",
    "link_name",
    "link_section",
    "track_caller",
    "target_feature",
    "instruction_set",
    "automatically_derived",
    "unsafe",
    "clippy",
    "rustfmt",
    "diagnostic",
];

/// Tags of the records a file declares (`<tag> <known> <path> [extra]`, see `adapters::rust`).
pub const FN: &str = "fn";
pub const TYPE: &str = "type";
pub const OTHER: &str = "other";
pub const MOD: &str = "mod";
pub const FILE: &str = "file";
pub const USE: &str = "use";
pub const GLOB: &str = "glob";

/// Where an import came from: a `use` item of a module, of a function body, or a `mod x;`.
pub const LEVEL_USE: u32 = 0;
pub const LEVEL_BODY: u32 = 1;
pub const LEVEL_MOD: u32 = 2;
