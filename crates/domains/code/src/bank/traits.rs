//! The literals of the code domain's intrinsics: the trait keys a node carries, the words they take, and how each
//! rolls up the containment. What each word means in each language is `docs/spec/12-INTRINSICS.md`.

use kernel::model::annotation::Aggregation;

/// The intrinsics' name: the domain's own, no annotation namespace may take it.
pub const NAME: &str = "code";
/// The trait set's version: bumped when a key or a word changes meaning.
pub const VERSION: &str = "1";
/// What produced the traits: this crate, at its version.
pub const PROVENANCE: &str = concat!("egraph-code@", env!("CARGO_PKG_VERSION"));

/// Trait keys.
pub const KIND: &str = "kind";
pub const OWNER: &str = "owner";
pub const VISIBILITY: &str = "visibility";
pub const ASYNC: &str = "async";
pub const TEST: &str = "test";
pub const ENTRY: &str = "entry";
pub const DECORATORS: &str = "decorators";
pub const LANGUAGE: &str = "language";

/// `kind` words.
pub const FUNCTION: &str = "function";
pub const METHOD: &str = "method";
pub const NESTED: &str = "nested";

/// `visibility` words.
pub const PUBLIC: &str = "public";
pub const INTERNAL: &str = "internal";
pub const PRIVATE: &str = "private";

/// How each trait rolls up: words gather as sets, flags (written only when true) count the nodes carrying them.
pub const ROLLUP: &[(&str, Aggregation)] = &[
    (KIND, Aggregation::Set),
    (VISIBILITY, Aggregation::Set),
    (ASYNC, Aggregation::Count),
    (TEST, Aggregation::Count),
    (ENTRY, Aggregation::Count),
    (DECORATORS, Aggregation::Set),
    (LANGUAGE, Aggregation::Set),
];

/// `language` words, one per language the domain reads.
pub const PYTHON: &str = "python";
pub const GO: &str = "go";
pub const RUST: &str = "rust";
pub const TYPESCRIPT: &str = "typescript";
pub const JAVASCRIPT: &str = "javascript";
pub const C: &str = "c";
pub const CPP: &str = "cpp";
pub const JAVA: &str = "java";

/// Script extensions that are TypeScript; every other script extension is JavaScript.
pub const TYPESCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts"];

#[cfg(test)]
mod tests;
