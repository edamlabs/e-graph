//! Python's own literals: the file names an import lands on and the source root Archify looks under.

/// The extension it reads, without the dot.
pub const EXTENSION: &str = "py";
/// The file that makes a directory a regular package.
pub const INIT: &str = "__init__.py";
/// The conventional source root, bare and as a path prefix.
pub const SRC: &str = "src";
pub const SRC_DIR: &str = "src/";
/// The segment between a function and the functions nested in it.
pub const LOCALS: &str = "<locals>";
/// The module a type-checking guard comes from, and the guard.
pub const TYPING: &str = "typing";
pub const TYPE_CHECKING: &str = "TYPE_CHECKING";
/// The calls that load a module by name: bare, and as an attribute of `importlib`.
pub const LOADERS: &[&str] = &["__import__", "import_module"];
pub const IMPORT_MODULE: &str = "import_module";
pub const IMPORTLIB: &str = "importlib";
/// The prefixes that make a name a dunder, a private, a test, a test class.
pub const DUNDER: &str = "__";
pub const PRIVATE: &str = "_";
pub const TEST: &str = "test";
pub const TEST_CLASS: &str = "Test";
/// The main guard: `if __name__ == "__main__"`.
pub const NAME: &str = "__name__";
pub const MAIN: &str = "__main__";
