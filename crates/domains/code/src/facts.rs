//! What every language adapter returns for one file: the only thing the model reads.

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
    /// Leading dots of a relative import; 0 when absolute.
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
    /// Names the file declares for other files' imports to land on, in its language's own form
    /// (a package, a type, an item path); empty where the path alone locates it.
    pub declares: Vec<String>,
}
