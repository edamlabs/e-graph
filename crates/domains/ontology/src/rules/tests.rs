use kernel::model::graph::Severity;

use crate::facts::{Facts, Restriction};
use crate::model::{Entry, Ontologies};
use crate::rules::run;

fn of(facts: Vec<Facts>) -> Ontologies {
    Ontologies {
        title: "t".to_owned(),
        files: (facts.into_iter().enumerate())
            .map(|(i, facts)| Entry {
                path: format!("f{i}.ttl"),
                hash: "h".to_owned(),
                facts,
            })
            .collect(),
        cap: 10,
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (format!("http://x/{a}"), format!("http://x/{b}")))
        .collect()
}

fn named(list: &[&str]) -> Vec<String> {
    list.iter().map(|c| format!("http://x/{c}")).collect()
}

fn labelled(list: &[&str]) -> Vec<(String, String)> {
    list.iter()
        .map(|c| (format!("http://x/{c}"), (*c).to_owned()))
        .collect()
}

fn kinds(signals: &[kernel::model::graph::Signal], kind: &str) -> Vec<Vec<String>> {
    signals
        .iter()
        .filter(|s| s.kind == kind)
        .map(|s| s.nodes.clone())
        .collect()
}

#[test]
fn a_cycle_through_files_and_a_class_its_own_superclass_are_found() {
    let signals = run(&of(vec![
        Facts {
            classes: named(&["A", "B", "C", "D"]),
            supers: pairs(&[("A", "B"), ("D", "D"), ("C", "A")]),
            labels: labelled(&["A", "B", "C", "D"]),
            ..Facts::default()
        },
        Facts {
            classes: named(&["B"]),
            supers: pairs(&[("B", "A")]),
            ..Facts::default()
        },
    ]));
    assert_eq!(
        kinds(&signals, "subclass-cycle"),
        [vec!["class:http://x/A", "class:http://x/B"], vec!["class:http://x/D"]]
    );
    assert!(
        signals
            .iter()
            .filter(|s| s.kind == "subclass-cycle")
            .all(|s| s.severity == Severity::Warning)
    );
}

#[test]
fn a_clean_hierarchy_raises_nothing() {
    let signals = run(&of(vec![Facts {
        classes: named(&["A", "B"]),
        supers: pairs(&[("A", "B")]),
        labels: labelled(&["A", "B"]),
        ..Facts::default()
    }]));
    assert_eq!(signals, []);
}

#[test]
fn unlabelled_live_classes_are_named_and_deprecated_ones_spared() {
    let signals = run(&of(vec![Facts {
        classes: named(&["A", "B", "Old"]),
        labels: labelled(&["A"]),
        deprecated: named(&["Old"]),
        ..Facts::default()
    }]));
    assert_eq!(kinds(&signals, "unlabelled"), [vec!["class:http://x/B"]]);
}

#[test]
fn a_deprecated_class_still_leaned_on_is_named_with_its_users() {
    let signals = run(&of(vec![Facts {
        classes: named(&["Old", "Live", "Other", "Gone"]),
        supers: pairs(&[("Live", "Old"), ("Gone", "Old")]),
        restrictions: vec![Restriction {
            class: "http://x/Other".to_owned(),
            property: "http://x/p".to_owned(),
            filler: "http://x/Old".to_owned(),
        }],
        labels: labelled(&["Old", "Live", "Other", "Gone"]),
        deprecated: named(&["Old", "Gone"]),
        ..Facts::default()
    }]));
    assert_eq!(
        kinds(&signals, "deprecated-in-use"),
        [vec![
            "class:http://x/Old",
            "class:http://x/Live",
            "class:http://x/Other"
        ]]
    );
}

#[test]
fn a_class_proved_empty_in_two_files_is_named_once_as_an_error() {
    let signals = run(&of(vec![
        Facts {
            classes: named(&["Empty", "Fine"]),
            labels: labelled(&["Empty", "Fine"]),
            unsatisfiable: named(&["Empty"]),
            ..Facts::default()
        },
        Facts {
            unsatisfiable: named(&["Empty"]),
            ..Facts::default()
        },
    ]));
    assert_eq!(kinds(&signals, "unsatisfiable"), [vec!["class:http://x/Empty"]]);
    let severities: Vec<Severity> = signals
        .iter()
        .filter(|s| s.kind == "unsatisfiable")
        .map(|s| s.severity)
        .collect();
    assert_eq!(severities, [Severity::Error]);
}

#[test]
fn a_file_the_reasoner_could_not_classify_is_named_with_why() {
    let signals = run(&of(vec![
        Facts::default(),
        Facts {
            unreasoned: Some("conversion from horned-owl: inverse roles".to_owned()),
            ..Facts::default()
        },
    ]));
    assert_eq!(kinds(&signals, "unreasoned"), [vec!["ontology:f1.ttl"]]);
    let messages: Vec<&str> = signals.iter().filter_map(|s| s.message.as_deref()).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.ends_with("(conversion from horned-owl: inverse roles)"))
    );
}
