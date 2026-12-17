//! The literals of a locator and of a uri: the keys of `source`, what ends a scheme, and the scheme of a bare path.

/// The keys of a node's `source` the resolver reads without parsing it whole.
pub const URI: &str = "uri";
pub const RANGE: &str = "range";
pub const HASH: &str = "hash";

/// Between a scheme and the rest of a uri.
pub const SEPARATOR: &str = "://";

/// The scheme of a plain path, as the code domain writes its files.
pub const FILE: &str = "file";
