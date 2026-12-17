//! The scheduler: source annotators beside the parse, then per stage node and partition annotators in parallel, graph
//! annotators alone, a barrier, and the patches sorted and applied through the core's own types.
//!
//! One annotator is all or nothing: a failure anywhere in its calls discards every value it put, so what the run
//! keeps never depends on which call a thread reached first.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use egraph_core::model::annotation::{AnnotationError, Document, ErrorKind, Layers, SCHEMA, Values};
use egraph_core::model::graph::{Graph, Node};
use rayon::prelude::*;

use crate::annotator::Failure;
use crate::annotator::{Content, Entry, GRAPH, Input, Mode, Patch, Registry, SOURCE, Scope};
use crate::{Error, Source};

/// Nodes per message to an annotator of node scope: one message per chunk, never one per node.
pub const CHUNK: usize = 256;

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

/// The graph's shape the inputs are cut from, built once: ids, ancestry, relations, subtrees.
struct Index {
    ids: HashMap<String, usize>,
    uris: HashMap<String, usize>,
    parent: Vec<Option<usize>>,
    out: Vec<Vec<usize>>,
    inn: Vec<Vec<usize>>,
    roots: Vec<usize>,
    members: Vec<Vec<usize>>,
}

impl Index {
    fn of(graph: &Graph) -> Self {
        let ids: HashMap<String, usize> = graph.nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect();
        let mut uris = HashMap::new();
        graph.nodes.iter().enumerate().for_each(|(i, node)| {
            let source = node.source.as_ref();
            let uri = source.and_then(|s| s.get("uri")?.as_str());
            let ranged = source.is_some_and(|s| s.get("range").is_some());
            uri.filter(|_| !ranged).into_iter().for_each(|uri| {
                uris.entry(uri.to_owned()).or_insert(i);
            });
        });
        let parent: Vec<Option<usize>> = graph
            .nodes
            .iter()
            .map(|n| n.parent.as_deref().and_then(|p| ids.get(p).copied()))
            .collect();
        let mut out = vec![Vec::new(); graph.nodes.len()];
        let mut inn = vec![Vec::new(); graph.nodes.len()];
        graph.edges.iter().enumerate().for_each(|(e, edge)| {
            let ends = (ids.get(&edge.from), ids.get(&edge.to));
            ends.0.into_iter().for_each(|&f| out[f].push(e));
            ends.1.into_iter().for_each(|&t| inn[t].push(e));
        });
        let part_of: Vec<usize> = (0..graph.nodes.len()).map(|i| Self::of_root(&parent, i)).collect();
        let roots: Vec<usize> = (0..graph.nodes.len()).filter(|&i| part_of[i] == i).collect();
        let slot: HashMap<usize, usize> = roots.iter().enumerate().map(|(s, &r)| (r, s)).collect();
        let mut members = vec![Vec::new(); roots.len()];
        part_of
            .iter()
            .enumerate()
            .for_each(|(i, root)| members[slot[root]].push(i));
        Self {
            ids,
            uris,
            parent,
            out,
            inn,
            roots,
            members,
        }
    }

    /// The root above `node`; a node inside a containment cycle is its own root, so the walk always ends.
    fn of_root(parent: &[Option<usize>], node: usize) -> usize {
        let mut at = node;
        for _ in 0..=parent.len() {
            match parent[at] {
                Some(up) => at = up,
                None => return at,
            }
        }
        node
    }

    /// The text `node` stands for: its file whole, or the bytes its range spans; none without both ends of it.
    fn content<'t>(node: &Node, texts: &'t Texts) -> Option<&'t str> {
        let source = node.source.as_ref()?;
        let text = texts.get(source.get("uri")?.as_str()?)?;
        source.get("range").map_or(Some(text.as_str()), |range| {
            let at = |key: &str| usize::try_from(range.get(key)?.as_u64()?).ok();
            text.get(at("start")?..at("end")?)
        })
    }

    fn input_node<'g>(&self, graph: &'g Graph, at: usize, reads: &[String], texts: Option<&'g Texts>) -> Input<'g> {
        let node = &graph.nodes[at];
        let ancestors = std::iter::successors(self.parent[at], |&up| self.parent[up].filter(|&next| next != at))
            .take(graph.nodes.len())
            .map(|up| &graph.nodes[up])
            .collect();
        Input::Node {
            node,
            ancestors,
            incoming: self.inn[at].iter().map(|&e| &graph.edges[e]).collect(),
            outgoing: self.out[at].iter().map(|&e| &graph.edges[e]).collect(),
            reads: Self::reading(graph.annotations.nodes.get(&node.id), reads),
            content: texts.and_then(|texts| Self::content(node, texts)),
        }
    }

    fn input_partition<'g>(&self, graph: &'g Graph, slot: usize, reads: &[String]) -> Input<'g> {
        let root = self.roots[slot];
        let nodes: Vec<&Node> = self.members[slot].iter().map(|&i| &graph.nodes[i]).collect();
        let mut touching: Vec<usize> = self.members[slot]
            .iter()
            .flat_map(|&i| self.out[i].iter().chain(&self.inn[i]).copied())
            .collect();
        touching.sort_unstable();
        touching.dedup();
        Input::Partition {
            root: &graph.nodes[root],
            edges: touching.into_iter().map(|e| &graph.edges[e]).collect(),
            reads: nodes
                .iter()
                .filter_map(|n| {
                    let seen = Self::reading(graph.annotations.nodes.get(&n.id), reads);
                    (!seen.is_empty()).then_some((n.id.as_str(), seen))
                })
                .collect(),
            nodes,
        }
    }

    /// The layers of `reads` among what a node carries.
    fn reading(layers: Option<&Layers>, reads: &[String]) -> Layers {
        layers.map_or_else(BTreeMap::new, |layers| {
            reads
                .iter()
                .filter_map(|name| layers.get(name).map(|values| (name.clone(), values.clone())))
                .collect()
        })
    }
}

/// The scheduler over a registry, for the entries whose mode is `mode`.
pub struct Schedule<'r> {
    registry: &'r Registry,
    mode: Mode,
    texts: Option<&'r Texts>,
}

impl<'r> Schedule<'r> {
    #[must_use]
    pub const fn new(registry: &'r Registry, mode: Mode) -> Self {
        Self {
            registry,
            mode,
            texts: None,
        }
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
                Scope::Node => (0..n)
                    .step_by(CHUNK)
                    .map(|from| Work::Nodes(at, from..(from + CHUNK).min(n)))
                    .collect(),
                Scope::Partition => (0..index.roots.len()).map(|slot| Work::Partition(at, slot)).collect(),
                Scope::Source | Scope::Graph => Vec::new(),
            })
            .collect()
    }

    fn run_work(&self, graph: &Graph, index: &Index, work: &Work) -> (usize, Option<Result<Patch, Failure>>) {
        match work {
            Work::Nodes(at, range) => {
                let entry = &self.registry.entries()[*at];
                let manifest = entry.annotator.manifest();
                let inputs: Vec<Input<'_>> = range
                    .clone()
                    .filter(|&i| {
                        graph.nodes[i]
                            .source
                            .as_ref()
                            .and_then(|s| s.get("uri")?.as_str())
                            .is_none_or(|uri| manifest.wants(uri))
                    })
                    .map(|i| {
                        let texts = self.texts.filter(|_| manifest.content == Content::Node);
                        index.input_node(graph, i, &manifest.reads, texts)
                    })
                    .collect();
                (*at, (!inputs.is_empty()).then(|| Self::run_call(entry, &inputs)))
            }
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
            let plan = self.run_plan(&index, &graph, &parallel);
            let done = AtomicUsize::new(0);
            let results: Vec<(usize, Option<Result<Patch, Failure>>)> = plan
                .par_iter()
                .map(|work| {
                    let out = self.run_work(&graph, &index, work);
                    #[allow(clippy::cast_precision_loss, reason = "a progress fraction")]
                    progress(
                        (position as f64 + (done.fetch_add(1, Ordering::Relaxed) + 1) as f64 / plan.len() as f64)
                            / total as f64,
                    );
                    out
                })
                .collect();
            let mut stage_gathers: BTreeMap<usize, Gather> = BTreeMap::new();
            for (at, result) in results {
                if let Some(r) = result {
                    stage_gathers.entry(at).or_default().take(r);
                }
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
