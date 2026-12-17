//! The literals of the findings: Archify's codes, thresholds, titles, entry files (`evaluate/rules/**` and
//! `overlay/atlas.mjs` @ 694919b8).

/// A finding code: the rule that raised it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    ImportCycle,
    Cycle,
    Hub,
    Concentration,
    InternalLeak,
    Complexity,
    Boundary,
    Duplicate,
}

impl Code {
    /// The code as it names the signal's kind.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ImportCycle => "coupling/import-cycle",
            Self::Cycle => "coupling/cycle",
            Self::Hub => "coupling/hub",
            Self::Concentration => "coupling/concentration",
            Self::InternalLeak => "coupling/internal-leak",
            Self::Complexity => "complexity/function",
            Self::Boundary => "architecture/boundary",
            Self::Duplicate => "redundancy/duplicate-block",
        }
    }

    /// The first four letters of the dimension, which open the id.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Complexity => "COMP",
            Self::Boundary => "ARCH",
            Self::Duplicate => "REDU",
            Self::ImportCycle | Self::Cycle | Self::Hub | Self::Concentration | Self::InternalLeak => "COUP",
        }
    }
}

/// Hex digits of the digest an id keeps.
pub const ID_DIGITS: usize = 12;
/// Appended to an identity, with the repeat number from 2, when a finding repeats one already taken.
pub const REPEAT: char = '#';

/// How a module is named in an id's identity, by what it is.
pub const ANCHOR_DIR: &str = "dir:";
pub const ANCHOR_FILE: &str = "file:";

/// Titles, as Atlas gives them.
pub const TITLE_IMPORT_CYCLE: &str = "Import cycle · ";
pub const TITLE_FILES: &str = " files";
pub const TITLE_CYCLE: &str = "Module cycle · ";
pub const TITLE_MODULES: &str = " modules";
pub const TITLE_HUB: &str = "Hub · ";
pub const TITLE_CONCENTRATION: &str = "Concentration · ";
pub const TITLE_LARGE: &str = "Large file · ";
pub const TITLE_LEAK: &str = "Internal imports · ";
pub const TITLE_CALL: &str = "()";
pub const TITLE_BOUNDARY: &str = " → ";
pub const TITLE_DUPLICATE: &str = " tokens match in ";
pub const TITLE_AND: &str = " and ";

/// The keys of an analysis configuration, Archify's shape: the boundary rule reads `boundaries`.
pub const CONFIG_BOUNDARIES: &str = "boundaries";
/// Why a configuration is refused, Archify's words (`config/boundaries-invalid`).
pub const BOUNDARIES_SHAPE: &str = "\"boundaries\" must be an object with \"layers\" and \"rules\".";
pub const BOUNDARIES_LAYERS: &str = "\"boundaries.layers\" must name at least one layer.";
pub const BOUNDARIES_GLOBS: &str = "needs one or more path globs.";
pub const BOUNDARIES_RULES: &str = "\"boundaries.rules\" must list at least one rule.";
pub const BOUNDARIES_FROM: &str = "names an unknown layer in \"from\":";
pub const BOUNDARIES_ONE_OF: &str = "must have exactly one of \"allow\" or \"disallow\".";
pub const BOUNDARIES_UNKNOWN: &str = "names an unknown layer:";

/// The `duplicates` key and what Archify reads in it (`evaluate/rules/redundancy/jscpd.mjs`): its settings, their
/// limits, and its reasons. The engine runs in this process, so `executable` and `timeoutMs` are read and refused
/// when malformed, and are otherwise of no use.
pub const CONFIG_DUPLICATES: &str = "duplicates";
pub const DUPLICATES_ENABLED: &str = "enabled";
pub const DUPLICATES_EXECUTABLE: &str = "executable";
pub const DUPLICATES_IDENTIFIERS: &str = "identifiers";
pub const DUPLICATES_CONSISTENT: &str = "consistent";
pub const DUPLICATES_EXACT: &str = "exact";
/// A setting that is a whole number: its key, the most it may be, what it is when unset.
pub type Whole = (&'static str, u64, u64);
pub const DUPLICATES_TOKENS: Whole = ("minTokens", 1_000_000, 50);
pub const DUPLICATES_LINES: Whole = ("minLines", 1_000_000, 5);
pub const DUPLICATES_TIMEOUT: Whole = ("timeoutMs", 300_000, 30_000);
pub const DUPLICATES_BYTES: Whole = ("maxFileBytes", 100_000_000, 1_000_000);
/// Every key the rule reads.
pub const DUPLICATES_KNOWN: [&str; 7] = [
    DUPLICATES_ENABLED,
    DUPLICATES_EXECUTABLE,
    DUPLICATES_IDENTIFIERS,
    DUPLICATES_TOKENS.0,
    DUPLICATES_LINES.0,
    DUPLICATES_TIMEOUT.0,
    DUPLICATES_BYTES.0,
];
pub const DUPLICATES_OBJECT: &str = "must be configured in an object.";
pub const DUPLICATES_BOOLEAN: &str = "must be true or false.";
pub const DUPLICATES_UNSUPPORTED: &str = "is not a supported setting.";
pub const DUPLICATES_WHOLE_PREFIX: &str = "must be a whole number from 1 to ";
pub const DUPLICATES_IDENTIFIERS_ONE_OF: &str = "must be \"exact\" or \"consistent\".";
pub const DUPLICATES_EXECUTABLE_NAMED: &str = "must name the jscpd executable.";
/// The extensions the rule reads per dialect, as Archify's `EXTENSIONS` list them; no other file is a candidate.
pub const DUPLICATES_PYTHON: &[&str] = &["py"];
pub const DUPLICATES_SCRIPT: &[&str] = &["js", "mjs", "cjs", "ts", "mts", "cts", "jsx", "tsx"];
pub const DUPLICATES_JAVA: &[&str] = &["java"];
pub const DUPLICATES_GO: &[&str] = &["go"];
pub const DUPLICATES_RUST: &[&str] = &["rs"];

/// A module that this many modules depend on and that depends on this many is a hub.
pub const HUB_FAN_IN: usize = 5;
pub const HUB_FAN_OUT: usize = 5;

/// Concentration: the share of the other modules that reach a module, the share of the lines it holds, the lines of
/// a large file, and the fewest modules for the shares to mean anything.
pub const REACH_SHARE: f64 = 0.5;
pub const SIZE_SHARE: f64 = 0.4;
pub const FILE_LINES: u32 = 1500;
pub const MIN_MODULES: usize = 6;

/// The fewest internal files of a module without an entry that other modules must reach for a leak.
pub const LEAK_FILES: usize = 3;
/// The file names that are a module's entry: an index of a script, a package initializer.
pub const ENTRIES: &[&str] = &[
    "index.js",
    "index.jsx",
    "index.ts",
    "index.tsx",
    "index.cjs",
    "index.cjsx",
    "index.cts",
    "index.ctsx",
    "index.mjs",
    "index.mjsx",
    "index.mts",
    "index.mtsx",
    "__init__.py",
];
/// Path segments of bundled third-party code, which is imported the way its bundler laid it out.
pub const VENDORED: &[&str] = &["vendor", "vendored", "third_party", "third-party"];

/// The measures from which a function is a finding.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub complexity: u32,
    pub nesting: u32,
}

pub const INFO: Limits = Limits {
    complexity: 15,
    nesting: 5,
};
pub const WARNING: Limits = Limits {
    complexity: 25,
    nesting: 6,
};
