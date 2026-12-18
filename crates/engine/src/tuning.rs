//! How the engine spreads a run: the largest message it sends, how many threads it uses, and how large a job a door
//! answers inline. Every default is what the engine did before it could be tuned.

use rayon::ThreadPool;
use serde::{Deserialize, Serialize};

/// The engine's tuning; `annotators.toml` may carry it as a `[tuning]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tuning {
    /// The most nodes one message to a node annotator carries.
    pub batch: usize,
    /// Threads the annotators of a run may use; 0 is rayon's default (one per core).
    pub workers: usize,
    /// The most nodes a door runs inline: above it the ask must be async. The engine only carries the number.
    pub inline_limit: usize,
}

impl Default for Tuning {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Tuning {
    /// What the engine did before it could be tuned.
    pub const DEFAULT: Self = Self {
        batch: 256,
        workers: 0,
        inline_limit: 5_000,
    };

    /// Nodes per message for `nodes` of work. With `workers` left at 0 it is `batch`, as the engine always sent;
    /// with `workers` set, an even share of the work per worker, never above `batch`, never below one.
    #[must_use]
    pub fn batch_of(&self, nodes: usize) -> usize {
        let most = self.batch.max(1);
        match self.workers {
            0 => most,
            workers => (nodes / workers).clamp(1, most),
        }
    }

    /// A pool of exactly `workers` threads, or none when the default pool is the one asked for.
    #[must_use]
    pub fn pool(&self) -> Option<ThreadPool> {
        (self.workers != 0)
            .then(|| rayon::ThreadPoolBuilder::new().num_threads(self.workers).build().ok())
            .flatten()
    }
}
