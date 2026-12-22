//! Every literal the filesystem domain means something by.

use kernel::model::annotation::Aggregation;

/// The label of a directory node: a container.
pub const DIRECTORY: &str = "Directory";
/// The label of a file node: a unit.
pub const FILE: &str = "File";

/// The id prefix of a directory; the root's id is the prefix alone.
pub const DIRECTORY_ID: &str = "dir:";
/// The id prefix of a file.
pub const FILE_ID: &str = "file:";
/// Characters an id escapes, each with its escape: `%` first, so an escape is never read twice. `#` keeps a name like
/// `x#units` from minting an id the core reserves.
pub const ESCAPES: [(&str, &str); 2] = [("%", "%25"), ("#", "%23")];

/// Size of a file in bytes: what the view draws a unit by.
pub const BYTES: &str = "bytes";
/// Newlines in a text file.
pub const LINES: &str = "lines";
/// Tokens of a text file, as an LLM would count them.
pub const TOKENS: &str = "tokens";

/// Whether a file is text or binary.
pub const KIND: &str = "kind";
/// The word `kind` takes for a text file.
pub const TEXT: &str = "text";
/// The word `kind` takes for a binary file.
pub const BINARY: &str = "binary";
/// A file's format by its content (a media type), when its bytes say it.
pub const FORMAT: &str = "format";
/// A text file's language, when its name or content says it.
pub const LANGUAGE: &str = "language";

/// The locator key of a file's path, as the content door resolves it.
pub const URI: &str = "uri";
/// The locator key of a file's digest.
pub const HASH: &str = "hash";

/// The intrinsics namespace of this domain.
pub const NAME: &str = "filesystem";
/// The version of the traits this domain writes.
pub const VERSION: &str = "1";
/// Who writes them.
pub const PROVENANCE: &str = concat!("filesystem@", env!("CARGO_PKG_VERSION"));
/// How each trait rolls up a directory.
pub const ROLLUP: [(&str, Aggregation); 3] = [
    (KIND, Aggregation::Set),
    (FORMAT, Aggregation::Set),
    (LANGUAGE, Aggregation::Set),
];

/// The theme the view asks the renderer for: not the code domain's, so a tree of folders looks like one.
pub const THEME: &str = "moss";

/// Bytes a binary sniff reads: a NUL among them makes the file binary, as git and ripgrep decide.
pub const HEAD: usize = 8192;
/// Bytes an estimated token stands for, measured over the bench corpus (median 3.0; four undercounts by 23%).
pub const BYTES_PER_TOKEN: u64 = 3;
/// The prop of the root naming how its tokens were counted.
pub const COUNT: &str = "tokens";
