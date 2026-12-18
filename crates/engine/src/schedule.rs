//! The scheduler: source annotators beside the parse, then per stage node and partition annotators in parallel, graph
//! annotators alone, a barrier, and the patches sorted and applied through the core's own types.
//!
//! One annotator is all or nothing: a failure anywhere in its calls discards every value it put, so what the run
//! keeps never depends on which call a thread reached first.

mod cascade;
mod index;

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use egraph_core::model::annotation::{AnnotationError, Document, ErrorKind, SCHEMA, Values};
use egraph_core::model::graph::Graph;
use rayon::prelude::*;

use crate::annotator::Failure;
use crate::annotator::{Cascade, Content, Entry, GRAPH, Input, Mode, Patch, Registry, SOURCE, Scope};
use crate::schedule::index::Index;
use crate::tuning::Tuning;
use crate::{Error, Source};

/// What a source annotator said about one source: its entry, and the patch or the failure.
#[derive(Debug)]
pub struct SourceRun {
    pub entry: usize,
    pub result: Result<Patch, Failure>,
}

/// The texts of a scan's sources by uri, kept only for those read as their own bytes.
pub type Texts = HashMap<String, String>;

/// What a run of the annotators leaves: the graph carrying their values, and one document per annotator.
#[derive(Debug)]
pub struct Annotated {
    pub graph: Graph,
    pub documents: Vec<Document>,
}

/// The calls one annotator made, gathered in a fixed order.
#[derive(Default)]
struct Gather {
    patch: Patch,
    failures: Vec<Failure>,
}

impl Gather {
    fn take(&mut self, result: Result<Patch, Failure>) {
        match result {
            Ok(patch) => self.patch.extend(patch),
            Err(failure) => self.failures.push(failure),
        }
    }
}

/// One call to make.
enum Work {
    Nodes(usize, Range<usize>),
    Partition(usize, usize),
}

/// The scheduler over a registry, for the entries whose mode is `mode`.
pub struct Schedule<'r> {
    registry: &'r Registry,
    mode: Mode,
    texts: Option<&'r Texts>,
    tuning: Tuning,
}

impl<'r> Schedule<'r> {
    #[must_use]
    pub const fn new(registry: &'r Registry, mode: Mode) -> Self {
        Self {
            registry,
            mode,
            texts: None,
            tuning: Tuning::DEFAULT,
        }
    }

    /// The same schedule spread as `tuning` says.
    #[must_use]
    pub const fn tuned(self, tuning: Tuning) -> Self {
        Self { tuning, ..self }
    }

    /// The same schedule, handing node annotators that ask for content the text their node stands for.
    #[must_use]
    pub const fn reading(self, texts: &'r Texts) -> Self {
        Self {
            texts: Some(texts),
            ..self
        }
    }

    /// Whether an entry of this schedule asks for content: only then are the scan's texts worth keeping.
    #[must_use]
    pub fn asks(&self) -> bool {
        self.registry.entries().iter().any(|e| {
            let manifest = e.annotator.manifest();
            manifest.mode == self.mode && manifest.content == Content::Node
        })
    }

    fn run_message(payload: &(dyn Any + Send)) -> String {
        payload
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panicked".to_owned())
    }

    /// One call, its panic caught and its deadline held: past it the result is discarded.
    fn run_call(entry: &Entry, inputs: &[Input<'_>]) -> Result<Patch, Failure> {
        let started = Instant::now();
        let result = panic::catch_unwind(AssertUnwindSafe(|| entry.annotator.run_batch(inputs)))
            .map_err(|payload| Failure::panic(Self::run_message(payload.as_ref())))?;
        match result {
            Ok(_) if started.elapsed() > entry.deadline => Err(Failure::timeout(format!(
                "no answer within its {} ms deadline",
                entry.deadline.as_millis()
            ))),
            other => other,
        }
    }

    /// Whether the entry at `at` takes part: its mode is the schedule's and its scope is one of `scopes`.
    fn run_takes(&self, entry: &Entry, scopes: &[Scope]) -> bool {
        let manifest = entry.annotator.manifest();
        manifest.mode == self.mode && scopes.contains(&manifest.scope)
    }

    /// What every source annotator says about one source; runs beside the parse, so in parallel.
    #[must_use]
    pub fn source(&self, source: &Source) -> Vec<SourceRun> {
        self.registry
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| self.run_takes(e, &[Scope::Source]) && e.annotator.manifest().wants(&source.path))
            .map(|(entry, e)| {
                let input = [Input::Source {
                    path: &source.path,
                    text: &source.text,
                }];
                let result = Self::run_call(e, &input).map_err(|failure| match failure.kind {
                    ErrorKind::Panic => failure.about(format!("{SOURCE}{}", source.path)),
                    _ => failure,
                });
                SourceRun { entry, result }
            })
            .collect()
    }

    /// The work of node and partition annotators of the entries at `slots`, in a fixed order.
    fn run_plan(&self, index: &Index, graph: &Graph, slots: &[usize]) -> Vec<Work> {
        let n = graph.nodes.len();
        slots
            .iter()
            .flat_map(|&at| match self.registry.entries()[at].annotator.manifest().scope {
                Scope::Node => {
                    let batch = self.tuning.batch_of(n);
                    (0..n)
                        .step_by(batch)
                        .map(|from| Work::Nodes(at, from..(from + batch).min(n)))
                        .collect()
                }
                Scope::Partition => (0..index.roots.len()).map(|slot| Work::Partition(at, slot)).collect(),
                Scope::Source | Scope::Graph => Vec::new(),
            })
            .collect()
    }

    /// One call over `nodes` for the node annotator at `at`; none when the annotator wants none of them.
    fn run_nodes(
        &self,
        graph: &Graph,
        index: &Index,
        at: usize,
        nodes: impl Iterator<Item = usize>,
        below: Option<&HashMap<usize, Values>>,
    ) -> Option<Result<Patch, Failure>> {
        let entry = &self.registry.entries()[at];
        let manifest = entry.annotator.manifest();
        let inputs: Vec<Input<'_>> = nodes
            .filter(|&i| {
                graph.nodes[i]
                    .source
                    .as_ref()
                    .and_then(|s| s.get("uri")?.as_str())
                    .is_none_or(|uri| manifest.wants(uri))
            })
            .map(|i| {
                let texts = self.texts.filter(|_| manifest.content == Content::Node);
                index.input_node(graph, i, &manifest.reads, texts, below)
            })
            .collect();
        (!inputs.is_empty()).then(|| Self::run_call(entry, &inputs))
    }

    fn run_work(&self, graph: &Graph, index: &Index, work: &Work) -> (usize, Option<Result<Patch, Failure>>) {
        match work {
            Work::Nodes(at, range) => (*at, self.run_nodes(graph, index, *at, range.clone(), None)),
            Work::Partition(at, slot) => {
                let entry = &self.registry.entries()[*at];
                let input = [index.input_partition(graph, *slot, &entry.annotator.manifest().reads)];
                (*at, Some(Self::run_call(entry, &input)))
            }
        }
    }

    /// The document of an entry: its values resolved to nodes, sorted, and the failures and refusals recorded.
    fn run_document(entry: &Entry, gather: Gather, index: &Index, graph: &Graph) -> Document {
        let manifest = entry.annotator.manifest();
        let name = &manifest.namespace.name;
        let mut document = Document {
            schema: SCHEMA.to_owned(),
            namespace: manifest.namespace.clone(),
            graph: Values::new(),
            nodes: BTreeMap::new(),
            errors: gather.failures.iter().map(|f| f.record(name)).collect(),
            digest: None,
        };
        let mut patch = gather.patch;
        patch.sort_by(|a, b| (&a.target, &a.key).cmp(&(&b.target, &b.key)));
        let refused = |target: &str, message: String| AnnotationError {
            namespace: name.clone(),
            kind: ErrorKind::Refused,
            message,
            target: Some(target.to_owned()),
        };
        let kept = gather.failures.is_empty();
        patch.into_iter().filter(|_| kept).for_each(|put| {
            let node = put
                .target
                .strip_prefix(SOURCE)
                .map_or_else(|| index.ids.get(&put.target), |uri| index.uris.get(uri));
            let resolved = (put.target == GRAPH).then_some(None).or_else(|| node.map(|&i| Some(i)));
            let fits = manifest
                .namespace
                .rollup
                .get(&put.key)
                .is_none_or(|how| resolved.is_none_or(|n| n.is_none()) || how.fits(&put.value));
            match (resolved, fits) {
                (None, _) => document
                    .errors
                    .push(refused(&put.target, format!("target `{}` names no node", put.target))),
                (Some(_), false) => document.errors.push(refused(
                    &put.target,
                    format!("`{}` is {}, which its roll-up cannot take", put.key, put.value),
                )),
                (Some(None), true) => {
                    document.graph.insert(put.key, put.value);
                }
                (Some(Some(at)), true) => {
                    document
                        .nodes
                        .entry(graph.nodes[at].id.clone())
                        .or_default()
                        .insert(put.key, put.value);
                }
            }
        });
        document.errors.sort();
        document.errors.dedup();
        document
    }

    /// Run every entry of the schedule's mode over `graph` and apply what they put.
    ///
    /// `sources` is what the source annotators said while the parse ran; `progress` hears the fraction done.
    ///
    /// # Errors
    /// The core refusing the merge of what the annotators wrote: a bug of the engine, never of an annotator.
    pub fn run(
        &self,
        graph: Graph,
        sources: Vec<SourceRun>,
        progress: &(dyn Fn(f64) + Sync),
    ) -> Result<Annotated, Error> {
        // ### `workers` bounds the annotators: their parallel calls run on a pool of that size, not on the default one.
        match self.tuning.pool() {
            Some(pool) => pool.install(|| self.run_stages(graph, sources, progress)),
            None => self.run_stages(graph, sources, progress),
        }
    }

    fn run_stages(
        &self,
        mut graph: Graph,
        sources: Vec<SourceRun>,
        progress: &(dyn Fn(f64) + Sync),
    ) -> Result<Annotated, Error> {
        let entries = self.registry.entries();
        let mut documents = Vec::new();
        let mut errors: Vec<AnnotationError> = self.registry.refused().to_vec();
        let index = Index::of(&graph);
        let mut gathers: BTreeMap<usize, Gather> = BTreeMap::new();
        for s in sources {
            gathers.entry(s.entry).or_default().take(s.result);
        }
        let early: Vec<Document> = (0..entries.len())
            .filter(|&at| self.run_takes(&entries[at], &[Scope::Source]))
            .map(|at| Self::run_document(&entries[at], gathers.remove(&at).unwrap_or_default(), &index, &graph))
            .collect();
        graph = Self::run_apply(graph, &early)?;
        documents.extend(early);
        let stages: BTreeSet<u32> = entries
            .iter()
            .filter(|e| self.run_takes(e, &[Scope::Node, Scope::Partition, Scope::Graph]))
            .map(|e| e.annotator.manifest().stage)
            .collect();
        let total = stages.len();
        for (position, stage) in stages.iter().enumerate() {
            let at_stage = |scopes: &[Scope]| -> Vec<usize> {
                (0..entries.len())
                    .filter(|&at| {
                        self.run_takes(&entries[at], scopes) && entries[at].annotator.manifest().stage == *stage
                    })
                    .collect()
            };
            let parallel = at_stage(&[Scope::Node, Scope::Partition]);
            let (cascading, flat): (Vec<usize>, Vec<usize>) = parallel
                .iter()
                .partition(|&&at| entries[at].annotator.manifest().cascade == Cascade::Up);
            let plan = self.run_plan(&index, &graph, &flat);
            let units = plan.len() + cascading.len() * self.cascade_units(&index);
            let done = AtomicUsize::new(0);
            let tick = || {
                #[allow(clippy::cast_precision_loss, reason = "a progress fraction")]
                progress(
                    (position as f64 + (done.fetch_add(1, Ordering::Relaxed) + 1) as f64 / units as f64) / total as f64,
                );
            };
            let results: Vec<(usize, Option<Result<Patch, Failure>>)> = plan
                .par_iter()
                .map(|work| {
                    let out = self.run_work(&graph, &index, work);
                    tick();
                    out
                })
                .collect();
            let mut stage_gathers: BTreeMap<usize, Gather> = BTreeMap::new();
            for (at, result) in results {
                if let Some(r) = result {
                    stage_gathers.entry(at).or_default().take(r);
                }
            }
            for at in cascading {
                stage_gathers.insert(at, self.run_cascade(&graph, &index, at, &tick));
            }
            for at in at_stage(&[Scope::Graph]) {
                let result = Self::run_call(&entries[at], &[Input::Graph { graph: &graph }]);
                stage_gathers.entry(at).or_default().take(result);
            }
            let stage_documents: Vec<Document> = parallel
                .into_iter()
                .chain(at_stage(&[Scope::Graph]))
                .map(|at| {
                    Self::run_document(
                        &entries[at],
                        stage_gathers.remove(&at).unwrap_or_default(),
                        &index,
                        &graph,
                    )
                })
                .collect();
            graph = Self::run_apply(graph, &stage_documents)?;
            documents.extend(stage_documents);
            #[allow(clippy::cast_precision_loss, reason = "a progress fraction")]
            progress((position + 1) as f64 / total as f64);
        }
        errors.sort();
        errors.dedup();
        graph.annotation_errors.extend(errors);
        graph.annotation_errors.sort();
        graph.annotation_errors.dedup();
        Ok(Annotated { graph, documents })
    }

    fn run_apply(graph: Graph, documents: &[Document]) -> Result<Graph, Error> {
        egraph_core::merge(graph, documents).map_err(|e| Error {
            path: "annotations".into(),
            source: std::io::Error::other(e.to_string()),
        })
    }
}
