//! The domain's findings over the merged files, every one deterministic: classes that are their own superclass,
//! terms with no label, and deprecated terms something live still leans on. Components come from the core.

use std::collections::{BTreeSet, HashMap, HashSet};

use kernel::algo::Digraph;
use kernel::algo::components::scc;
use kernel::model::graph::{Severity, Signal};

use crate::bank;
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
    format!(
        "{}{}",
        bank::CLASS_ID,
        bank::ESCAPES
            .iter()
            .fold(iri.to_owned(), |text, (from, to)| text.replace(from, to))
    )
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
    let groups = scc(&graph)
        .cycles()
        .into_iter()
        .chain(selves.into_iter().map(|c| vec![c]));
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

/// Every finding of the domain, by kind, each kind in the order the files state its subjects.
#[must_use]
pub fn run(ontologies: &Ontologies) -> Vec<Signal> {
    let classes = Classes::of(ontologies);
    cycles(ontologies, &classes)
        .into_iter()
        .chain(unlabelled(ontologies, &classes))
        .chain(deprecated_in_use(ontologies))
        .collect()
}

#[cfg(test)]
mod tests;
