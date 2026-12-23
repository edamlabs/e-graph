//! The domain's findings over the merged files, every one deterministic: classes that are their own superclass,
//! terms with no label, deprecated terms something live still leans on, and — when the scan reasons — classes the
//! reasoner proves empty and files it could not classify. Components come from the core.

use std::collections::{BTreeSet, HashMap, HashSet};

use kernel::algo::Digraph;
use kernel::algo::components::scc;
use kernel::model::graph::{Graph, Severity, Signal};

use crate::bank;
use crate::facts::Violation;
use crate::model::Ontologies;

/// Every class across the files, first mention first, and its index.
struct Classes<'a> {
    order: Vec<&'a str>,
    index: HashMap<&'a str, usize>,
}

impl<'a> Classes<'a> {
    fn of(ontologies: &'a Ontologies) -> Self {
        let mut index = HashMap::new();
        let order = (ontologies.files.iter())
            .flat_map(|e| &e.facts.classes)
            .filter_map(|c| {
                let next = index.len();
                index.entry(c.as_str()).or_insert(next);
                (index[c.as_str()] == next).then_some(c.as_str())
            })
            .collect();
        Self { order, index }
    }
}

fn signal(kind: &str, key: &str, severity: Severity, message: String, nodes: Vec<String>) -> Signal {
    Signal {
        id: format!("{kind}:{key}"),
        kind: kind.to_owned(),
        severity,
        message: Some(message),
        nodes,
        edges: Vec::new(),
        props: None,
    }
}

fn class_id(iri: &str) -> String {
    Ontologies::graph_id(bank::CLASS_ID, iri)
}

/// Classes that are their own superclass, alone (`A ⊑ A`) or through others (`A ⊑ B ⊑ A`).
fn cycles(ontologies: &Ontologies, classes: &Classes<'_>) -> Vec<Signal> {
    let supers = || ontologies.files.iter().flat_map(|e| &e.facts.supers);
    let edges =
        supers().filter_map(|(sub, sup)| Some((*classes.index.get(sub.as_str())?, *classes.index.get(sup.as_str())?)));
    let graph = Digraph::new(classes.order.len(), edges);
    let selves: BTreeSet<usize> = supers()
        .filter(|(sub, sup)| sub == sup)
        .filter_map(|(sub, _)| classes.index.get(sub.as_str()).copied())
        .collect();
    let cycles = scc(&graph).cycles();
    let grouped: HashSet<usize> = cycles.iter().flatten().copied().collect();
    let groups = cycles
        .into_iter()
        .chain(selves.into_iter().filter(|c| !grouped.contains(c)).map(|c| vec![c]));
    groups
        .map(|members| {
            let iris: Vec<&str> = members.iter().map(|&m| classes.order[m]).collect();
            signal(
                bank::SUBCLASS_CYCLE,
                iris[0],
                Severity::Warning,
                format!("{} {}", bank::TITLE_SUBCLASS_CYCLE, iris.join(" ⊑ ")),
                iris.iter().map(|iri| class_id(iri)).collect(),
            )
        })
        .collect()
}

/// Live classes with neither `rdfs:label` nor `skos:prefLabel`.
fn unlabelled(ontologies: &Ontologies, classes: &Classes<'_>) -> Vec<Signal> {
    let labelled: HashSet<&str> = (ontologies.files.iter())
        .flat_map(|e| e.facts.labels.iter().map(|(term, _)| term.as_str()))
        .collect();
    let deprecated = deprecated(ontologies);
    (classes.order.iter())
        .filter(|c| !labelled.contains(*c) && !deprecated.contains(*c))
        .map(|c| {
            signal(
                bank::UNLABELLED,
                c,
                Severity::Info,
                format!("{} {c}", bank::TITLE_UNLABELLED),
                vec![class_id(c)],
            )
        })
        .collect()
}

fn deprecated(ontologies: &Ontologies) -> HashSet<&str> {
    (ontologies.files.iter())
        .flat_map(|e| e.facts.deprecated.iter().map(String::as_str))
        .collect()
}

/// Deprecated classes a live class still names as superclass or as a restriction's filler.
fn deprecated_in_use(ontologies: &Ontologies) -> Vec<Signal> {
    let deprecated = deprecated(ontologies);
    let facts = || ontologies.files.iter().map(|e| &e.facts);
    let uses = facts()
        .flat_map(|f| f.supers.iter().map(|(sub, sup)| (sub.as_str(), sup.as_str())))
        .chain(facts().flat_map(|f| f.restrictions.iter().map(|r| (r.class.as_str(), r.filler.as_str()))))
        .filter(|(user, used)| deprecated.contains(used) && !deprecated.contains(user));
    let mut leaners: Vec<(&str, BTreeSet<&str>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    uses.for_each(|(user, used)| {
        let slot = *at.entry(used).or_insert_with(|| {
            leaners.push((used, BTreeSet::new()));
            leaners.len() - 1
        });
        leaners[slot].1.insert(user);
    });
    leaners
        .into_iter()
        .map(|(used, by)| {
            signal(
                bank::DEPRECATED_IN_USE,
                used,
                Severity::Warning,
                format!("{} {used} ({} users)", bank::TITLE_DEPRECATED_IN_USE, by.len()),
                std::iter::once(class_id(used))
                    .chain(by.iter().map(|u| class_id(u)))
                    .collect(),
            )
        })
        .collect()
}

/// Classes the reasoner proves empty, each once, in file order.
fn unsatisfiable(ontologies: &Ontologies, classes: &Classes<'_>) -> Vec<Signal> {
    let mut seen = HashSet::new();
    (ontologies.files.iter())
        .flat_map(|e| e.facts.unsatisfiable.iter().map(move |c| (e, c)))
        .filter(|(_, c)| seen.insert(c.as_str()))
        .map(|(e, c)| {
            let node = if classes.index.contains_key(c.as_str()) {
                class_id(c)
            } else {
                Ontologies::graph_id(bank::ONTOLOGY_ID, &e.path)
            };
            signal(
                bank::UNSATISFIABLE,
                c,
                Severity::Error,
                format!("{} {c}", bank::TITLE_UNSATISFIABLE),
                vec![node],
            )
        })
        .collect()
}

/// Files the reasoner could not classify, and why.
fn unreasoned(ontologies: &Ontologies) -> Vec<Signal> {
    (ontologies.files.iter())
        .filter_map(|e| Some((e, e.facts.unreasoned.as_ref()?)))
        .map(|(e, why)| {
            signal(
                bank::UNREASONED,
                &e.path,
                Severity::Info,
                format!("{} {} ({why})", bank::TITLE_UNREASONED, e.path),
                vec![Ontologies::graph_id(bank::ONTOLOGY_ID, &e.path)],
            )
        })
        .collect()
}

fn shacl_message(v: &Violation) -> String {
    let at = [v.path.as_deref(), v.value.as_deref(), v.message.as_deref()];
    let tail: Vec<&str> = at.into_iter().flatten().collect();
    let component = v.component.rsplit('#').next().unwrap_or(&v.component);
    format!(
        "{} {} {component} {}",
        bank::TITLE_SHACL_VIOLATION,
        v.focus,
        tail.join(" ")
    )
    .trim_end()
    .to_owned()
}

/// What SHACL found over the tree, when it ran: each result on its focus — the class or the drawn individual it
/// names, the tree otherwise — or, when the validator could not run, why.
#[must_use]
pub fn shacl(ontologies: &Ontologies, found: Option<&Result<Vec<Violation>, String>>, graph: &Graph) -> Vec<Signal> {
    let ids: HashSet<&str> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    let root = || bank::TREE_ID.to_owned();
    let stated = |focus: &str| {
        (ontologies.files.iter())
            .find(|e| e.facts.individuals.iter().any(|(i, _)| i == focus))
            .map(|e| Ontologies::graph_id(bank::ONTOLOGY_ID, &e.path))
    };
    let place = |focus: &str| {
        [bank::CLASS_ID, bank::INDIVIDUAL_ID]
            .into_iter()
            .map(|prefix| Ontologies::graph_id(prefix, focus))
            .find(|id| ids.contains(id.as_str()))
            .or_else(|| stated(focus))
            .unwrap_or_else(root)
    };
    let mut counted: Vec<(String, &Violation, usize)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    match found {
        None => Vec::new(),
        Some(Err(why)) => vec![signal(
            bank::UNVALIDATED,
            "tree",
            Severity::Info,
            format!("{} {why}", bank::TITLE_UNVALIDATED),
            vec![root()],
        )],
        Some(Ok(violations)) => (violations.iter())
            .map(|v| {
                let key = [
                    Some(v.focus.as_str()),
                    Some(v.component.as_str()),
                    v.path.as_deref(),
                    v.value.as_deref(),
                ]
                .map(Option::unwrap_or_default)
                .join("|");
                (key, v)
            })
            .fold(&mut counted, |counted, (key, v)| {
                let slot = *at.entry(key.clone()).or_insert_with(|| {
                    counted.push((key, v, 0));
                    counted.len() - 1
                });
                counted[slot].2 += 1;
                counted
            })
            .iter()
            .map(|(key, v, n)| {
                let many = (*n > 1).then(|| format!(" ({n} results: blank foci are not named)"));
                signal(
                    bank::SHACL_VIOLATION,
                    key,
                    v.severity,
                    shacl_message(v) + &many.unwrap_or_default(),
                    vec![place(&v.focus)],
                )
            })
            .collect(),
    }
}

/// Every finding of the domain, by kind, each kind in the order the files state its subjects.
#[must_use]
pub fn run(ontologies: &Ontologies) -> Vec<Signal> {
    let classes = Classes::of(ontologies);
    cycles(ontologies, &classes)
        .into_iter()
        .chain(unlabelled(ontologies, &classes))
        .chain(deprecated_in_use(ontologies))
        .chain(unsatisfiable(ontologies, &classes))
        .chain(unreasoned(ontologies))
        .collect()
}

#[cfg(test)]
mod tests;
