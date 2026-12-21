//! The bench contract's vocabulary: the algorithms, what they need and what they return, whichever system runs them.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

/// Result column holding a vertex id, in the statements of every engine.
pub const ID: &str = "id";
/// Result column holding an algorithm's value.
pub const VALUE: &str = "value";

/// The algorithms of the bench contract: the core's own names (`kernel::algo`), one set on every side.
pub use kernel::algo::Algorithm;

/// One value of an algorithm's output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Int(i64),
    Real(f64),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(v) => write!(f, "{v}"),
            Self::Real(v) => write!(f, "{v}"),
        }
    }
}

/// What an algorithm returns: vertex id to value.
pub type Output = BTreeMap<String, Value>;

/// What an algorithm needs besides the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    pub source: Option<String>,
    pub damping: f64,
    pub iterations: u32,
    pub threads: usize,
    /// Every edge also reads backwards.
    pub undirected: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            source: None,
            damping: 0.85,
            iterations: 20,
            threads: 1,
            undirected: false,
        }
    }
}

/// An algorithm's output and what the engine spent on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub output: Output,
    /// Time to build the engine's in-memory projection; zero where the engine runs on its store.
    pub project: Duration,
    pub algorithm: Duration,
}
