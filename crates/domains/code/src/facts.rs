//! What every language adapter returns for one file: the only thing the model reads. The facts layer owns every
//! shape an adapter returns; a language whose resolution needs more than functions and imports carries it in
//! [`Extra`], one typed variant each.

pub mod cpp;
pub mod java;
pub mod rust;

/// A function, method or nested function, with Archify's measures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Qualified name inside its file: `Class.method`, `outer.<locals>.inner`.
    pub name: String,
    /// 1-based line of its header.
    pub line: u32,
    /// 1-based line its body ends on.
    pub end: u32,
    /// Cyclomatic complexity.
    pub complexity: u32,
    /// Deepest block nesting.
    pub nesting: u32,
}

/// An import as written, before it is resolved to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// Leading dots of a relative import (Python); 0 when absolute.
    pub level: u32,
    /// The dotted module, empty for `from . import x`.
    pub module: String,
    /// Imported names, sorted; `*` for a whole-module import.
    pub names: Vec<String>,
}

/// One parsed file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Lines of the file, by its language's rule.
    pub loc: u32,
    pub functions: Vec<Function>,
    pub imports: Vec<Import>,
    /// What the file's language needs besides them.
    pub extra: Extra,
}

/// The language-specific facts of a file: one closed variant for each language whose resolution needs them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Extra {
    #[default]
    None,
    Cpp(cpp::CppFacts),
    Java(java::JavaFacts),
    Rust(rust::RustFacts),
}

impl Facts {
    /// Lines as Archify counts them: `\n`, `\r\n` or `\r` ends one; a trailing terminator adds none; empty is 0.
    #[must_use]
    pub fn loc_of(text: &str) -> u32 {
        let bytes = text.as_bytes();
        let breaks = bytes
            .iter()
            .enumerate()
            .filter(|&(at, &byte)| byte == b'\n' || (byte == b'\r' && bytes.get(at + 1) != Some(&b'\n')))
            .count();
        let trailing = usize::from(text.ends_with(['\n', '\r']));
        u32::try_from((breaks + 1 - trailing) * usize::from(!text.is_empty())).unwrap_or(u32::MAX)
    }
}
