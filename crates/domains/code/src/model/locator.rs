//! The locator a file and a function carry in `source`: the file and the digest of its bytes on the file; where in it
//! a function lies on the function, which finds the digest by its uri. The core keeps it opaque; `egraph-content`
//! reads it back.

use egraph_engine::Source;
use serde_json::{Value, json};

use crate::bank;
use crate::facts::Function;

/// Builds the `source` of the nodes that stand for text.
pub struct Locator;

impl Locator {
    /// A file is the whole of its bytes: its uri and their digest.
    #[must_use]
    pub fn file(source: &Source) -> Value {
        json!({ bank::URI: source.path, bank::HASH: source.hash })
    }

    /// A function is a range of its file: its line, and the bytes it spans unless the file's text is not its bytes. It
    /// carries no digest: one per file, on the file's node.
    #[must_use]
    pub fn function(source: &Source, function: &Function) -> Value {
        let (line, span) = (function.line, &function.span);
        let range = if source.lossy {
            json!({ bank::LINE: line })
        } else {
            json!({ bank::LINE: line, bank::START: span.start, bank::END: span.end })
        };
        json!({ bank::URI: source.path, bank::RANGE: range })
    }
}
