//! The keys of a row, as the statements name them and the drivers read them.

/// Result column holding the value of a statement of the user's own.
pub const VALUE: &str = "value";
/// Result column holding a count.
pub const COUNT: &str = "count";
/// Result column holding a server version.
pub const VERSION: &str = "version";

/// Node parameter and column keys.
pub mod node {
    pub const ID: &str = "id";
    pub const LABEL: &str = "label";
    pub const NAME: &str = "name";
    pub const PARENT: &str = "parent";
    pub const METRICS: &str = "metrics";
    pub const PROPS: &str = "props";
    pub const SOURCE: &str = "source";
    pub const TRAITS: &str = "traits";
}

/// Edge parameter and column keys.
pub mod edge {
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
    pub const LABEL: &str = "label";
    pub const WEIGHT: &str = "weight";
    pub const PROPS: &str = "props";
}

/// Statement parameter names.
pub mod param {
    pub const ROWS: &str = "rows";
    pub const SCOPE: &str = "scope";
    pub const IDS: &str = "ids";
    pub const NAME: &str = "name";
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
}
