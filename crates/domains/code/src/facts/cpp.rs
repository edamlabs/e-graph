//! The C and C++ adapters' facts: the includes of a file, as written.

/// An `#include` as written, before it is resolved to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Include {
    /// The path between the quotes or the angles.
    pub module: String,
    /// Written with quotes, so relative to the includer first; with angles, searched from the root only.
    pub quoted: bool,
}

/// What a C or C++ file carries besides its functions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CppFacts {
    pub includes: Vec<Include>,
}
