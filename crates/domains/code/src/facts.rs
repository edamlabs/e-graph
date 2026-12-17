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

/// How an import statement reaches its target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Static,
    /// A call that loads at run time: `import()`, `importlib.import_module`.
    Dynamic,
    /// A `CommonJS` `require()`, or `import x = require()`.
    Require,
    /// A `export … from`.
    Export,
}

/// When an import runs, beside the statement itself being there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Run {
    /// Inside a function or a deferred body: it runs when that is called, not when the file loads.
    pub lazy: bool,
    /// Behind a branch, a guard or a handler: it may not run at all.
    pub conditional: bool,
}

impl Run {
    /// The same code, where it runs when a function is called instead of when the file loads.
    #[must_use]
    pub const fn lazily(self) -> Self {
        Self { lazy: true, ..self }
    }

    /// The same code, behind a branch.
    #[must_use]
    pub const fn conditionally(self) -> Self {
        Self {
            conditional: true,
            ..self
        }
    }
}

/// What an import says about itself besides what it names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    pub kind: Kind,
    pub run: Run,
    /// A type-checking import: nothing is loaded.
    pub type_only: bool,
    /// Not written: the initializer of a package the import passes through.
    pub implicit: bool,
}

impl Flags {
    /// The same import, where it runs when a function is called instead of when the file loads.
    #[must_use]
    pub const fn lazily(self) -> Self {
        Self {
            run: self.run.lazily(),
            ..self
        }
    }

    /// The same import, behind a branch.
    #[must_use]
    pub const fn conditionally(self) -> Self {
        Self {
            run: self.run.conditionally(),
            ..self
        }
    }

    /// The same import, deferred and behind a branch.
    #[must_use]
    pub const fn deferred(self) -> Self {
        self.lazily().conditionally()
    }

    /// The same import, only for the type checker.
    #[must_use]
    pub const fn typed(self) -> Self {
        Self {
            type_only: true,
            ..self
        }
    }
}

impl Flags {
    /// Whether the import loads anything: a type-checking import does not.
    #[must_use]
    pub const fn loads(self) -> bool {
        !self.type_only
    }

    /// Whether the import runs whenever its file loads: not later, not behind a branch, and, in a script, not a
    /// dynamic `import()`, which is awaited.
    #[must_use]
    pub fn eager(self, dialect: Dialect) -> bool {
        let awaited = dialect == Dialect::Script && self.kind == Kind::Dynamic;
        self.loads() && !(self.run.lazy || self.run.conditional || awaited)
    }
}

/// The way a language's imports bind, which decides how the rules read its cycles and entry points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Python,
    /// JavaScript and TypeScript.
    Script,
    Go,
    Java,
    Rust,
    /// C and C++ includes.
    Include,
}

/// An import as written, before it is resolved to a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Import {
    /// Leading dots of a relative import (Python); 0 when absolute.
    pub level: u32,
    /// The dotted module, empty for `from . import x`.
    pub module: String,
    /// Imported names, sorted; `*` for a whole-module import.
    pub names: Vec<String>,
    pub flags: Flags,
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
