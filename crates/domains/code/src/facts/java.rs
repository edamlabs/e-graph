//! The Java adapter's facts: the package, the types a file declares, its import statements and its type references.
//!
//! An edge is a resolved type reference, not an import statement, so a file carries what resolution needs and the
//! scope resolves it once the whole project is known.

/// How an import statement binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// `import a.B;`
    Single,
    /// `import static a.B.member;`
    Static,
    /// `import a.*;`
    Wildcard,
}

/// An import statement of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub name: String,
    pub form: Form,
}

impl Statement {
    /// The last segment of the name.
    #[must_use]
    pub fn last(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }
}

/// A type name as written, with the declarations whose scope holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    /// The type whose `implements` clause holds it, as an index into the file's types.
    pub header: Option<usize>,
    /// The types whose member scope holds it, outermost first, as indices into the file's types.
    pub enclosing: Vec<usize>,
}

/// What a declared type is, as far as member lookup cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Class,
    Interface,
    Enumeration,
}

/// A type a file declares, outside any block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decl {
    pub name: String,
    pub full: String,
    /// How many types enclose it.
    pub depth: usize,
    pub shape: Shape,
    pub inheritable: bool,
    pub private: bool,
    /// Whether the first supertype is a superclass.
    pub extends: bool,
    pub supers: Vec<Site>,
    /// Names a static import of this type may bind: static members and member types.
    pub statics: Vec<String>,
}

/// What a Java file carries besides its functions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JavaFacts {
    pub package: String,
    /// Every type parameter and local type name of the file, sorted.
    pub shadowed: Vec<String>,
    pub types: Vec<Decl>,
    pub statements: Vec<Statement>,
    /// Every type reference whose scope is certain.
    pub references: Vec<Site>,
}
