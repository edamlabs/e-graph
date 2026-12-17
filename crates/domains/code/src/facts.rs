//! What every language adapter returns for one file: the only thing the model reads. The facts layer owns every
//! shape an adapter returns; a language whose resolution needs more than functions and imports carries it in
//! [`Extra`], one typed variant each.

pub mod cpp;
pub mod java;
pub mod rust;

use std::ops::Range;

/// Where a function is defined: at file level, in a type's body, or inside another function.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Callable {
    #[default]
    Function,
    /// In a class, struct, impl, trait or interface body: its owner is that type.
    Method,
    /// Inside another function's body.
    Nested,
}

/// Who may call a function, read in its language's own terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Callable from outside its package or module.
    Public,
    /// Callable inside its package, crate or subclasses, not from outside.
    Internal,
    /// Callable only inside its file, type or module.
    Private,
}

/// What a function is, beside what it measures: the code domain's traits, read by every adapter while it parses.
/// Absent knowledge stays absent: a visibility the language cannot say is `None`, never a guess.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traits {
    pub callable: Callable,
    /// The type a method belongs to: its class, struct, impl target, trait or interface.
    pub owner: Option<String>,
    pub visibility: Option<Visibility>,
    /// Declared `async`.
    pub asynchronous: bool,
    /// A test the language's own harness runs.
    pub test: bool,
    /// The program's entry point.
    pub entry: bool,
    /// Decorators, attributes or annotations on it, by name, sorted and distinct.
    pub decorators: Vec<String>,
}

/// A function, method or nested function, with Archify's measures and its traits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Function {
    /// Qualified name inside its file: `Class.method`, `outer.<locals>.inner`.
    pub name: String,
    /// 1-based line of its header.
    pub line: u32,
    /// 1-based line its body ends on.
    pub end: u32,
    /// Bytes of the file it spans, half-open: what its locator slices out.
    pub span: Range<u32>,
    /// Cyclomatic complexity.
    pub complexity: u32,
    /// Deepest block nesting.
    pub nesting: u32,
    pub traits: Traits,
}

impl Function {
    /// A byte range as a function keeps it; a file past 4 GiB saturates.
    #[must_use]
    pub fn span_of(range: Range<usize>) -> Range<u32> {
        let at = |offset| u32::try_from(offset).unwrap_or(u32::MAX);
        at(range.start)..at(range.end)
    }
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
    /// The file runs as a program by itself, beside any entry function: Python's `__main__` guard.
    pub entry: bool,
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
