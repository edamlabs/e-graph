//! Ontology files merged into the graph the core reads, both readings at once: every class a container nested under
//! its primary superclass and holding one term, every named superclass, restriction and extra type an edge between
//! terms, so `containment` folds the hierarchy and `dependency-layers` orders it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use kernel::model::annotation::{Annotations, Namespace, Values};
use kernel::model::graph::{self, Edge, Graph, Node};
use serde_json::{Value, json};

use crate::adapters::RdfAdapter;
use crate::bank;
use crate::facts::{Facts, Kind};

/// One file of the tree: its path from the root, the digest of its bytes and its facts.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub hash: String,
    pub facts: Facts,
}

/// The files read, merged: a class belongs to the first file that names it, a term's label is the first one stated.
#[derive(Debug, Clone)]
pub struct Ontologies {
    pub title: String,
    pub files: Vec<Entry>,
    /// Individuals drawn per class.
    pub cap: usize,
}

/// What the files say once merged, keyed by IRI.
struct Merged<'a> {
    owner: HashMap<&'a str, &'a str>,
    classes: Vec<&'a str>,
    primary: HashMap<&'a str, &'a str>,
    labels: HashMap<&'a str, &'a str>,
    deprecated: HashSet<&'a str>,
    ontology: HashMap<&'a str, &'a str>,
}

impl Ontologies {
    pub(crate) fn graph_id(prefix: &str, key: &str) -> String {
        let escaped = bank::ESCAPES
            .iter()
            .fold(key.to_owned(), |text, (from, to)| text.replace(from, to));
        format!("{prefix}{escaped}")
    }

    fn graph_merged(&self) -> Merged<'_> {
        let mut merged = Merged {
            owner: HashMap::new(),
            classes: Vec::new(),
            primary: HashMap::new(),
            labels: HashMap::new(),
            deprecated: HashSet::new(),
            ontology: HashMap::new(),
        };
        self.files.iter().for_each(|entry| {
            let facts = &entry.facts;
            facts.classes.iter().for_each(|class| {
                merged.owner.entry(class).or_insert_with(|| {
                    merged.classes.push(class);
                    &entry.path
                });
            });
            facts.supers.iter().for_each(|(sub, sup)| {
                (sub != sup).then(|| merged.primary.entry(sub).or_insert(sup));
            });
            facts.labels.iter().for_each(|(term, label)| {
                merged.labels.entry(term).or_insert(label);
            });
            merged.deprecated.extend(facts.deprecated.iter().map(String::as_str));
            if let Some(iri) = &facts.ontology {
                merged.ontology.entry(iri).or_insert(&entry.path);
            }
        });
        merged
    }

    fn graph_name<'a>(merged: &Merged<'a>, iri: &'a str) -> String {
        merged
            .labels
            .get(iri)
            .copied()
            .unwrap_or_else(|| iri.rsplit(['/', '#']).find(|s| !s.is_empty()).unwrap_or(iri))
            .to_owned()
    }

    fn graph_node(id: String, label: &str, name: String, parent: Option<String>, traits: Values) -> Node {
        Node {
            id,
            label: label.to_owned(),
            name,
            parent,
            metrics: BTreeMap::new(),
            props: None,
            source: None,
            traits,
        }
    }

    fn graph_traits(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> Values {
        pairs.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
    }

    fn graph_ontologies(&self) -> impl Iterator<Item = Node> + '_ {
        self.files.iter().map(|entry| {
            let facts = &entry.facts;
            let traits = [
                (bank::TRIPLES, Some(json!(facts.triples))),
                (bank::DROPPED, Some(json!(facts.dropped))),
                (bank::IRI, facts.ontology.as_ref().map(|iri| json!(iri))),
                (bank::ERROR, facts.error.as_ref().map(|e| json!(e))),
            ];
            Node {
                source: Some(json!({ bank::URI: entry.path, bank::HASH: entry.hash })),
                ..Self::graph_node(
                    Self::graph_id(bank::ONTOLOGY_ID, &entry.path),
                    bank::ONTOLOGY,
                    entry.path.rsplit('/').next().unwrap_or(&entry.path).to_owned(),
                    Some(Self::graph_id(bank::TREE_ID, "")),
                    Self::graph_traits(traits.into_iter().filter_map(|(k, v)| Some((k, v?)))),
                )
            }
        })
    }

    fn graph_classes<'a>(
        merged: &'a Merged<'a>,
        hidden: &'a HashMap<&'a str, usize>,
    ) -> impl Iterator<Item = Node> + 'a {
        merged.classes.iter().flat_map(move |&class| {
            let parent = merged.primary.get(class).map_or_else(
                || Self::graph_id(bank::ONTOLOGY_ID, merged.owner[class]),
                |sup| Self::graph_id(bank::CLASS_ID, sup),
            );
            let traits = || {
                Self::graph_traits(
                    [(bank::IRI, json!(class))].into_iter().chain(
                        merged
                            .deprecated
                            .contains(class)
                            .then(|| (bank::DEPRECATED, json!(true))),
                    ),
                )
            };
            let name = Self::graph_name(merged, class);
            let mut term = traits();
            term.extend(hidden.get(class).map(|count| (bank::HIDDEN.to_owned(), json!(count))));
            [
                Self::graph_node(
                    Self::graph_id(bank::CLASS_ID, class),
                    bank::CLASS,
                    name.clone(),
                    Some(parent),
                    traits(),
                ),
                Self::graph_node(
                    Self::graph_id(bank::TERM_ID, class),
                    bank::TERM,
                    name,
                    Some(Self::graph_id(bank::CLASS_ID, class)),
                    term,
                ),
            ]
        })
    }

    fn graph_kind(kind: Kind) -> &'static str {
        match kind {
            Kind::Object => bank::OBJECT,
            Kind::Data => bank::DATA,
            Kind::Annotation => bank::ANNOTATION,
        }
    }

    fn graph_properties<'a>(&'a self, merged: &'a Merged<'a>) -> impl Iterator<Item = Node> + 'a {
        let mut seen = HashSet::new();
        self.files.iter().flat_map(move |entry| {
            let homeless = entry
                .facts
                .properties
                .iter()
                .any(|p| p.domain.as_deref().is_none_or(|d| !merged.owner.contains_key(d)));
            let holder = homeless.then(|| {
                Self::graph_node(
                    Self::graph_id(bank::PROPERTIES_ID, &entry.path),
                    bank::PROPERTIES,
                    bank::PROPERTIES.to_owned(),
                    Some(Self::graph_id(bank::ONTOLOGY_ID, &entry.path)),
                    Values::new(),
                )
            });
            let properties: Vec<Node> = (entry.facts.properties.iter())
                .filter(|p| seen.insert(p.iri.as_str()))
                .map(|p| {
                    let parent = p
                        .domain
                        .as_deref()
                        .filter(|d| merged.owner.contains_key(d))
                        .map_or_else(
                            || Self::graph_id(bank::PROPERTIES_ID, &entry.path),
                            |d| Self::graph_id(bank::TERM_ID, d),
                        );
                    Self::graph_node(
                        Self::graph_id(bank::PROPERTY_ID, &p.iri),
                        bank::PROPERTY,
                        Self::graph_name(merged, &p.iri),
                        Some(parent),
                        Self::graph_traits([(bank::IRI, json!(p.iri)), (bank::KIND, json!(Self::graph_kind(p.kind)))]),
                    )
                })
                .collect();
            holder.into_iter().chain(properties)
        })
    }

    /// Individuals as elements of their first class's term, `cap` per class; `(drawn, extra types, hidden per class)`.
    fn graph_individuals<'a>(&'a self, merged: &'a Merged<'a>) -> (Vec<Node>, Vec<Edge>, HashMap<&'a str, usize>) {
        let mut placed: HashMap<&str, &str> = HashMap::new();
        let mut drawn: HashMap<&str, usize> = HashMap::new();
        let mut hidden: HashMap<&str, usize> = HashMap::new();
        let (mut nodes, mut edges) = (Vec::new(), Vec::new());
        self.files
            .iter()
            .flat_map(|e| &e.facts.individuals)
            .filter(|(_, class)| merged.owner.contains_key(class.as_str()))
            .for_each(|(individual, class)| match placed.get(individual.as_str()) {
                Some(&first) if first != class => edges.push(Self::graph_edge(
                    &Self::graph_id(bank::INDIVIDUAL_ID, individual),
                    &Self::graph_id(bank::TERM_ID, class),
                    bank::TYPE,
                )),
                Some(_) => {}
                None if drawn.get(class.as_str()).copied().unwrap_or(0) >= self.cap => {
                    *hidden.entry(class).or_default() += 1;
                }
                None => {
                    placed.insert(individual, class);
                    *drawn.entry(class).or_default() += 1;
                    nodes.push(Self::graph_node(
                        Self::graph_id(bank::INDIVIDUAL_ID, individual),
                        bank::INDIVIDUAL,
                        Self::graph_name(merged, individual),
                        Some(Self::graph_id(bank::TERM_ID, class)),
                        Self::graph_traits([(bank::IRI, json!(individual))]),
                    ));
                }
            });
        let drawn_ids: HashSet<String> = nodes.iter().map(|n| n.id.clone()).collect();
        edges.retain(|e| drawn_ids.contains(&e.from));
        (nodes, edges, hidden)
    }

    fn graph_edge(from: &str, to: &str, label: &str) -> Edge {
        Edge {
            from: from.to_owned(),
            to: to.to_owned(),
            label: label.to_owned(),
            weight: 1.0,
            props: None,
        }
    }

    fn graph_relations<'a>(&'a self, merged: &'a Merged<'a>) -> impl Iterator<Item = Edge> + 'a {
        let term = |iri: &str| Self::graph_id(bank::TERM_ID, iri);
        let known = |iri: &str| merged.owner.contains_key(iri);
        let mut seen = HashSet::new();
        self.files.iter().flat_map(move |entry| {
            let facts = &entry.facts;
            let supers = (facts.supers.iter())
                .filter(|(sub, sup)| sub != sup && known(sub) && known(sup))
                .map(|(sub, sup)| Self::graph_edge(&term(sub), &term(sup), bank::SUBCLASS));
            let restrictions = (facts.restrictions.iter())
                .filter(|r| known(&r.class) && known(&r.filler))
                .map(|r| {
                    Self::graph_edge(
                        &term(&r.class),
                        &term(&r.filler),
                        &Self::graph_name(merged, &r.property),
                    )
                });
            supers
                .chain(restrictions)
                .filter(|e| seen.insert((e.from.clone(), e.to.clone(), e.label.clone())))
                .collect::<Vec<_>>()
        })
    }

    fn graph_imports<'a>(&'a self, merged: &'a Merged<'a>) -> impl Iterator<Item = Edge> + 'a {
        self.files.iter().flat_map(move |entry| {
            entry.facts.imports.iter().filter_map(move |iri| {
                merged.ontology.get(iri.as_str()).map(|path| {
                    Self::graph_edge(
                        &Self::graph_id(bank::ONTOLOGY_ID, &entry.path),
                        &Self::graph_id(bank::ONTOLOGY_ID, path),
                        bank::IMPORTS,
                    )
                })
            })
        })
    }

    /// The domain's intrinsics declaration.
    #[must_use]
    pub fn declaration() -> Namespace {
        Namespace {
            name: bank::NAME.to_owned(),
            version: bank::VERSION.to_owned(),
            provenance: bank::PROVENANCE.to_owned(),
            rollup: bank::ROLLUP.iter().map(|&(key, how)| (key.to_owned(), how)).collect(),
            schema: None,
        }
    }

    /// Each file with what it imports inside the tree, transitively: the indices of the files reasoned over together,
    /// the file first, then the rest in tree order. An ontology IRI belongs to the first file stating it; an import the tree does not hold is not followed.
    #[must_use]
    pub fn closures(&self) -> Vec<Vec<usize>> {
        let mut stating: HashMap<&str, usize> = HashMap::new();
        self.files.iter().enumerate().for_each(|(i, entry)| {
            if let Some(iri) = &entry.facts.ontology {
                stating.entry(iri).or_insert(i);
            }
        });
        (0..self.files.len())
            .map(|start| {
                let mut reached = BTreeSet::from([start]);
                let mut frontier = vec![start];
                while let Some(at) = frontier.pop() {
                    let next = (self.files[at].facts.imports.iter())
                        .filter_map(|iri| stating.get(iri.as_str()).copied())
                        .filter(|i| reached.insert(*i))
                        .collect::<Vec<_>>();
                    frontier.extend(next);
                }
                std::iter::once(start)
                    .chain(reached.into_iter().filter(|&i| i != start))
                    .collect()
            })
            .collect()
    }

    /// What SHACL validates, as N-Triples, when some file holds shapes: every kept file's statements but its
    /// `owl:imports` — imports resolve inside the tree, and the tree is all here — and every named superclass the files
    /// state, so a shape's target class reaches the instances of its subclasses.
    #[must_use]
    pub fn shacl(&self) -> Option<String> {
        self.files.iter().any(|e| e.facts.shapes).then(|| {
            let kept = (self.files.iter().enumerate())
                .filter_map(|(i, e)| Some(RdfAdapter::statements(e.facts.statements.as_ref()?, &format!("f{i}"))))
                .flatten()
                .filter(|t| t.predicate.as_str() != bank::OWL_IMPORTS)
                .map(|t| t.to_string());
            let supers = (self.files.iter())
                .flat_map(|e| &e.facts.supers)
                .map(|(sub, sup)| format!("<{sub}> <{}> <{sup}>", bank::RDFS_SUB_CLASS_OF));
            kept.chain(supers).map(|line| line + " .\n").collect()
        })
    }

    /// The files as graph/0.1: the tree, its ontologies, classes and terms, properties, individuals; then edges.
    #[must_use]
    pub fn graph(&self) -> Graph {
        let merged = self.graph_merged();
        let (individuals, types, hidden) = self.graph_individuals(&merged);
        let root = Self::graph_node(
            Self::graph_id(bank::TREE_ID, ""),
            bank::TREE,
            self.title.clone(),
            None,
            Values::new(),
        );
        Graph {
            schema: graph::SCHEMA.to_owned(),
            domain: Some(bank::NAME.to_owned()),
            title: Some(self.title.clone()),
            nodes: std::iter::once(root)
                .chain(self.graph_ontologies())
                .chain(Self::graph_classes(&merged, &hidden))
                .chain(self.graph_properties(&merged))
                .chain(individuals)
                .collect(),
            edges: self
                .graph_relations(&merged)
                .chain(types)
                .chain(self.graph_imports(&merged))
                .collect(),
            signals: Vec::new(),
            intrinsics: Some(Self::declaration()),
            namespaces: Vec::new(),
            annotations: Annotations::default(),
            annotation_errors: Vec::new(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
