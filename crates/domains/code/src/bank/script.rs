//! The script adapter (JavaScript and TypeScript): its files, manifests, names and resolution table.

/// Extensions it reads.
pub const EXTENSIONS: &[&str] = &["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx"];

/// Files whose text it needs: package entries and compiler configurations.
pub const MANIFESTS: &[&str] = &["package.json", "tsconfig.json", "jsconfig.json", "tsconfig.base.json"];

/// The configurations a directory may hold, nearest-first by precedence.
pub const CONFIGS: &[&str] = &["tsconfig.json", "jsconfig.json"];

/// The package manifest, and the fields naming its entry, in precedence.
pub const PACKAGE: &str = "package.json";
pub const ENTRIES: &[&str] = &["types", "typings", "main"];

/// Directory a source root is named by: its files are one module, and so is each folder below it.
pub const SOURCE: &str = "src";

/// Names of functions the way Archify spells them.
pub const DEFAULT: &str = "default";
pub const CONSTRUCTOR: &str = "constructor";
pub const GET: &str = "get ";
pub const SET: &str = "set ";
pub const ANONYMOUS: &str = "<anonymous>";
pub const LOCALS: &str = ".<locals>.";
pub const CALLBACK: &str = "callback of";
pub const ELLIPSIS: char = '\u{2026}';

/// Longest label of a callback, of its literal, and of a callee told by its text.
pub const LABEL: usize = 60;
pub const LITERAL: usize = 40;
pub const CALLEE: usize = 20;

/// The call that loads a module by name.
pub const REQUIRE: &str = "require";

/// A file ending so declares types only.
pub const DECLARATIONS: &[&str] = &[".d.ts", ".d.mts", ".d.cts"];

/// Per original extension: the extensions tried for it, typed files first, plain scripts after. `""` is a
/// specifier without any.
pub const SUBSTITUTES: &[(&[&str], &[&str], &[&str])] = &[
    (&["", ".ts", ".d.ts", ".js"], &[".ts", ".tsx"], &[".js", ".jsx"]),
    (&[".tsx", ".jsx"], &[".tsx", ".ts"], &[".jsx", ".js"]),
    (&[".mjs", ".mts", ".d.mts"], &[".mts"], &[".mjs"]),
    (&[".cjs", ".cts", ".d.cts"], &[".cts"], &[".cjs"]),
];

/// The index a directory lands on when nothing else names it.
pub const INDEX: &str = "index";
