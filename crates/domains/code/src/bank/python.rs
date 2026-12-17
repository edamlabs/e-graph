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
