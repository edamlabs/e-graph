//! Every literal of the code domain that means something: selection, kinds, markers, labels.
//!
//! Selection and kinds are Archify's defaults (`config/defaults.json` @ 694919b8), kept equal for parity.

/// Paths never read.
pub const EXCLUDE: &[&str] = &[
    "**/node_modules/**",
    "**/dist/**",
    "**/build/**",
    "**/target/**/*.java",
    "**/coverage/**",
    "**/venv/**",
    "**/venv-*/**",
    "**/.venv/**",
    "**/site-packages/**",
    "**/__pycache__/**",
    "**/.pytest_cache/**",
    "**/.git/**",
    "**/_archive/**",
    "**/*.d.ts",
];

/// Files that are tests: parsed, resolved against, left out of the graph.
pub const TEST: &[&str] = &[
    "**/test/**",
    "**/tests/**",
    "**/__tests__/**",
    "**/*.test.*",
    "**/*.spec.*",
    "**/test_*.py",
    "**/*_test.py",
    "**/conftest.py",
    "**/*_test.go",
    "**/{vitest,jest,playwright,cypress}.config.*",
    "**/vitest.workspace.*",
    "**/karma.conf.*",
];

/// Files that are generated or vendored: same treatment as tests.
pub const GENERATED: &[&str] = &[
    "**/generated-*",
    "**/*.generated.*",
    "**/vendor/**",
    "**/vendored/**",
    "**/third_party/**",
    "**/third-party/**",
];

/// File names that make their directory a package boundary.
pub const MARKERS: &[&str] = &["package.json", "pyproject.toml", "__init__.py"];

/// Directory segments a module key keeps.
pub const DEPTH: usize = 2;
/// The prop of a file node whose bytes were not UTF-8: its facts were read from replaced text.
pub const LOSSY: &str = "lossy";
/// The hex digits of the hash that tells apart modules whose id slugs collide.
pub const COLLISION: usize = 8;

/// Node labels, as the view gives them roles.
pub const MODULE: &str = "Module";
pub const DIRECTORY: &str = "Directory";
pub const FILE: &str = "File";
pub const FUNCTION: &str = "Function";

/// How many container levels the view draws before the user unfolds: modules only, Archify's level.
pub const FOLD: u32 = 1;

/// The module prop holding its short label: Archify breaks growth ties by it.
pub const LABEL: &str = "label";

/// The ordering relation.
pub const IMPORTS: &str = "imports";

/// Metric keys.
pub const LOC: &str = "loc";
pub const COMPLEXITY: &str = "complexity";
pub const ORDER: &str = "order";
pub const NESTING: &str = "nesting";
pub const LENGTH: &str = "length";

/// The locator keys of a node's `source`: the file, where in it, and the digest of its bytes.
pub const URI: &str = "uri";
pub const RANGE: &str = "range";
pub const HASH: &str = "hash";
pub const LINE: &str = "line";
pub const START: &str = "start";
pub const END: &str = "end";

pub mod cpp;
pub mod go;
pub mod java;
pub mod python;
pub mod rules;
pub mod rust;
pub mod script;
pub mod traits;
