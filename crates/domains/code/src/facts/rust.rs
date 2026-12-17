//! The Rust adapter's facts: what a file declares for name resolution, and the `use` items it holds.
//!
//! A file is parsed alone, so resolution walks the crate's module tree later, in the scope, where the
//! manifests are known.

/// What a declared name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Function,
    Type,
    /// An inline `mod x { … }`.
    Module,
    /// A `mod x;` that names a file.
    File,
    /// A `use` that binds a name.
    Use,
    /// A `use` of a glob.
    Glob,
    Other,
}

/// A name a file declares, with where it sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub tag: Tag,
    /// Whether the item is certainly in the source profile.
    pub known: bool,
    /// The inline modules it sits in, outermost first.
    pub chain: Vec<String>,
    pub name: String,
    /// What the name stands for: the path a `use` binds, a `#[path]` of a `mod x;`.
    pub target: Option<String>,
}

/// Where an import came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A `use` item of a module.
    Use,
    /// A `use` item inside a function body.
    Body,
    /// A `mod x;`.
    Mod,
}

/// An import as written, before it is resolved to a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub origin: Origin,
    /// The path written, `::` leading an absolute one.
    pub module: String,
    /// The inline modules it sits in, outermost first.
    pub chain: Vec<String>,
    /// Whether the source profile cannot say it is there: a `mod x;` under a `cfg` it does not settle.
    pub conditional: bool,
}

/// What a Rust file carries besides its functions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RustFacts {
    pub items: Vec<Item>,
    pub uses: Vec<Use>,
}
