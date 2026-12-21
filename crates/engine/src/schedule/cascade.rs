//! The cascade: a node annotator that reads its children's values runs level by level, the deepest first, so a
//! parent always finds what its children wrote and never depends on which thread got there first.

use std::collections::HashMap;

use kernel::model::annotation::Values;
use kernel::model::graph::Graph;
use rayon::prelude::*;

use crate::annotator::{Failure, Patch};
use crate::schedule::index::Index;
use crate::schedule::{Gather, Schedule};

impl Schedule<'_> {
    /// How many calls a cascade makes: one per batch of each level.
    pub(super) fn cascade_units(&self, index: &Index) -> usize {
        index
            .levels
            .iter()
            .map(|level| level.len().div_ceil(self.tuning.batch_of(level.len())))
            .sum()
    }

    /// The annotator at `at` over every level in turn, each level in parallel batches; `tick` hears each batch done.
    ///
    /// A failing level ends the cascade: the annotator is all or nothing, so what is above could not be kept.
    pub(super) fn run_cascade(&self, graph: &Graph, index: &Index, at: usize, tick: &(dyn Fn() + Sync)) -> Gather {
        let mut written: HashMap<usize, Values> = HashMap::new();
        let mut gather = Gather::default();
        for level in &index.levels {
            let batch = self.tuning.batch_of(level.len());
            let results: Vec<Option<Result<Patch, Failure>>> = level
                .par_chunks(batch)
                .map(|chunk| {
                    let out = self.run_nodes(graph, index, at, chunk.iter().copied(), Some(&written));
                    tick();
                    out
                })
                .collect();
            let failed = results.iter().flatten().any(Result::is_err);
            for result in results.into_iter().flatten() {
                if let Ok(patch) = &result {
                    patch
                        .iter()
                        .filter_map(|put| index.ids.get(&put.target).map(|&node| (node, put)))
                        .for_each(|(node, put)| {
                            written
                                .entry(node)
                                .or_default()
                                .insert(put.key.clone(), put.value.clone());
                        });
                }
                gather.take(result);
            }
            if failed {
                break;
            }
        }
        gather
    }
}

#[cfg(test)]
mod tests;
