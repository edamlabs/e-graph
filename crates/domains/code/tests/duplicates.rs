//! `redundancy/duplicate-block` end to end on small trees: Archify's rule over jscpd 5.4.3's tokens, with its ids (the
//! digest of the rule and the identities of the two occurrences), its line ranges and its opt-in. The expected ids
//! and ranges are what Archify answers on the same files with jscpd 5.4.3 beside it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use std::fs;
use std::path::PathBuf;

use egraph_code::engine::Code;
use egraph_code::rules::config::Settings;
use egraph_core::model::graph::{Graph, Severity, Signal};
use serde_json::{Value, json};

const DUPLICATE: &str = "redundancy/duplicate-block";
const ON: &str = r#"{ "duplicates": { "enabled": true, "executable": "jscpd" } }"#;

fn scan(name: &str, files: &[(String, String)], config: &str) -> Graph {
    let root: PathBuf = std::env::temp_dir().join(format!("egraph-duplicates-{name}-{}", std::process::id()));
    for (path, text) in files {
        let at = root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    let code = Code::of(&[]).with_settings(Settings::parse(config).unwrap());
    let emit = egraph_engine::run(&code, &root).unwrap();
    fs::remove_dir_all(&root).unwrap();
    egraph_core::validate(&emit.graph, &emit.view).unwrap();
    emit.graph
}

fn found(graph: &Graph) -> Vec<Signal> {
    graph.signals.iter().filter(|s| s.kind == DUPLICATE).cloned().collect()
}

fn block() -> String {
    (0..12).fold(String::new(), |text, i| text + &format!("    x{i} = a + b * {i}\n"))
}

fn pair() -> Vec<(String, String)> {
    let nested = block()
        .lines()
        .fold(String::new(), |text, l| text + &format!("    {l}\n"));
    vec![
        (
            "pkg/one.py".to_owned(),
            format!(
                "def g(a, b):\n{}    return 1\n\n\ndef h(a, b):\n    return a\n",
                block()
            ),
        ),
        (
            "pkg/two.py".to_owned(),
            format!("import os\n\nclass K:\n    def m(self, a, b):\n{nested}        return 1\n"),
        ),
    ]
}

fn twice() -> Vec<(String, String)> {
    vec![(
        "twice.py".to_owned(),
        format!(
            "def g(a, b):\n{b}    return 1\n\n\ndef h(a, b):\n{b}    return 2\n",
            b = block()
        ),
    )]
}

fn places(signal: &Signal) -> Vec<(String, u64, u64, String)> {
    let mut places = signal.props.as_ref().unwrap()["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["file"].as_str().unwrap().to_owned(),
                l["line"].as_u64().unwrap(),
                l["endLine"].as_u64().unwrap(),
                l["symbol"].as_str().unwrap().to_owned(),
            )
        })
        .collect::<Vec<_>>();
    places.sort();
    places
}

#[test]
fn the_same_block_in_two_files_is_a_warning_with_archifys_id() {
    let graph = scan("pair", &pair(), ON);
    let signals = found(&graph);
    assert_eq!(signals.len(), 1);
    let signal = &signals[0];
    assert_eq!(
        (signal.id.as_str(), signal.severity, signal.nodes.clone()),
        (
            "REDU-a149f733a522",
            Severity::Warning,
            vec!["file:pkg/one.py".to_owned(), "file:pkg/two.py".to_owned()]
        )
    );
    assert_eq!(
        places(signal),
        [
            ("pkg/one.py".to_owned(), 1, 14, "g".to_owned()),
            ("pkg/two.py".to_owned(), 4, 17, "K.m".to_owned()),
        ]
    );
    let props = signal.props.as_ref().unwrap();
    assert_eq!(
        (&props["tokens"], &props["lines"], &props["kind"]),
        (&json!(91), &json!(14), &json!("exact"))
    );
}

#[test]
fn two_blocks_of_one_file_are_told_apart_by_their_place_in_it() {
    let graph = scan("twice", &twice(), ON);
    let signals = found(&graph);
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].id, "REDU-09e997a58cc2");
    assert_eq!(signals[0].nodes, ["file:twice.py"]);
    assert_eq!(
        places(&signals[0]),
        [
            ("twice.py".to_owned(), 1, 14, "g".to_owned()),
            ("twice.py".to_owned(), 17, 30, "h".to_owned()),
        ]
    );
}

#[test]
fn without_duplicates_or_disabled_the_rule_does_not_run() {
    assert_eq!(found(&scan("none", &pair(), "{}")).len(), 0);
    assert_eq!(
        found(&scan("off", &pair(), r#"{ "duplicates": { "enabled": false } }"#)).len(),
        0
    );
}

#[test]
fn a_block_under_the_thresholds_is_not_a_finding() {
    let lax = r#"{ "duplicates": { "enabled": true, "minTokens": 200 } }"#;
    assert_eq!(found(&scan("min-tokens", &pair(), lax)).len(), 0);
    let long = r#"{ "duplicates": { "enabled": true, "minLines": 30 } }"#;
    assert_eq!(found(&scan("min-lines", &pair(), long)).len(), 0);
}

#[test]
fn a_file_over_the_byte_limit_is_left_out() {
    let small = r#"{ "duplicates": { "enabled": true, "maxFileBytes": 100 } }"#;
    assert_eq!(found(&scan("max-bytes", &pair(), small)).len(), 0);
}

#[test]
fn a_malformed_duplicates_key_is_refused_with_archifys_reason() {
    let refused = |config: &str| Settings::parse(config).unwrap_err().0;
    let cases: [(Value, &str); 7] = [
        (json!([]), "duplicates.enabled must be configured in an object."),
        (json!({}), "duplicates.enabled must be true or false."),
        (
            json!({ "enabled": true, "mode": "mild" }),
            "duplicates.mode is not a supported setting.",
        ),
        (
            json!({ "enabled": true, "minTokens": 0 }),
            "duplicates.minTokens must be a whole number from 1 to 1000000.",
        ),
        (
            json!({ "enabled": true, "minLines": 1.5 }),
            "duplicates.minLines must be a whole number from 1 to 1000000.",
        ),
        (
            json!({ "enabled": true, "identifiers": "blind" }),
            "duplicates.identifiers must be \"exact\" or \"consistent\".",
        ),
        (
            json!({ "enabled": true, "executable": " " }),
            "duplicates.executable must name the jscpd executable.",
        ),
    ];
    for (duplicates, reason) in cases {
        assert_eq!(refused(&json!({ "duplicates": duplicates }).to_string()), reason);
    }
    assert!(
        Settings::parse(r#"{ "duplicates": { "enabled": false, "mode": "x" } }"#)
            .unwrap()
            .duplicates
            .is_none(),
        "a disabled rule reads nothing else"
    );
}
