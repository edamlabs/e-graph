//! The naming rule of typed ingest: case, what is dropped, the prefix, and the refusal of two labels with one name.

#![allow(clippy::unwrap_used, reason = "a failed lookup is the test failing")]

use crate::mode::Mode;
use crate::names::{Ident, Kind, Names, NamingError, pascal, upper_snake};
use crate::scope::Scope;
use kernel::model::graph::Graph;
use serde_json::json;

fn graph(nodes: &[&str], edges: &[&str]) -> Graph {
    serde_json::from_value(json!({
        "schema": "graph/0.1",
        "nodes": nodes.iter().enumerate()
            .map(|(i, label)| json!({"id": format!("n{i}"), "label": label, "name": "x"})).collect::<Vec<_>>(),
        "edges": edges.iter()
            .map(|label| json!({"from": "n0", "to": "n0", "label": label})).collect::<Vec<_>>(),
    }))
    .unwrap()
}

#[test]
fn pascal_cases_words_split_on_what_is_not_alphanumeric_and_on_case() {
    let cases = [
        ("Module", "Module"),
        ("module", "Module"),
        ("my-label", "MyLabel"),
        ("my_label", "MyLabel"),
        ("my label", "MyLabel"),
        ("myLabel", "MyLabel"),
        ("HTTPServer", "HTTPServer"),
        ("a.b/c", "ABC"),
        ("v2 api", "V2Api"),
    ];
    for (label, expected) in cases {
        assert_eq!(pascal(label).as_deref(), Some(expected), "{label}");
    }
}

#[test]
fn upper_snake_cases_words_split_on_what_is_not_alphanumeric_and_on_case() {
    let cases = [
        ("imports", "IMPORTS"),
        ("IMPORTS", "IMPORTS"),
        ("EDGE", "EDGE"),
        ("importsFrom", "IMPORTS_FROM"),
        ("imports-from", "IMPORTS_FROM"),
        ("imports from", "IMPORTS_FROM"),
        ("HTTPServer", "HTTP_SERVER"),
        ("a.b/c", "A_B_C"),
    ];
    for (label, expected) in cases {
        assert_eq!(upper_snake(label).as_deref(), Some(expected), "{label}");
    }
}

#[test]
fn a_label_without_a_letter_or_digit_has_no_name() {
    for label in ["", "---", "ü", "1st", "9"] {
        assert_eq!(pascal(label), None, "{label}");
        assert_eq!(upper_snake(label), None, "{label}");
    }
}

#[test]
fn names_map_every_label_of_the_graph() {
    let names = Names::of(&graph(&["Module", "my-file"], &["imports", "calls"]), None).unwrap();
    assert_eq!(names.node("Module").unwrap().as_str(), "Module");
    assert_eq!(names.node("my-file").unwrap().as_str(), "MyFile");
    assert_eq!(names.edge("imports").unwrap().as_str(), "IMPORTS");
    assert_eq!(names.edge("calls").unwrap().as_str(), "CALLS");
    assert!(names.node("File").is_none());
}

#[test]
fn a_prefix_goes_before_each_name_in_its_case() {
    let names = Names::of(&graph(&["Module"], &["imports"]), Some("code-graph")).unwrap();
    assert_eq!(names.node("Module").unwrap().as_str(), "CodeGraphModule");
    assert_eq!(names.edge("imports").unwrap().as_str(), "CODE_GRAPH_IMPORTS");
}

#[test]
fn two_node_labels_with_one_name_are_refused_naming_both() {
    let error = Names::of(&graph(&["my-label", "my_label", "Other"], &[]), None).unwrap_err();
    assert_eq!(
        error,
        NamingError::Collision {
            kind: Kind::Node,
            name: "MyLabel".to_owned(),
            labels: vec!["my-label".to_owned(), "my_label".to_owned()],
        }
    );
}

#[test]
fn two_edge_types_with_one_name_are_refused_naming_both() {
    let error = Names::of(&graph(&["A"], &["imports-from", "importsFrom"]), None).unwrap_err();
    assert_eq!(
        error,
        NamingError::Collision {
            kind: Kind::Edge,
            name: "IMPORTS_FROM".to_owned(),
            labels: vec!["imports-from".to_owned(), "importsFrom".to_owned()],
        }
    );
}

#[test]
fn a_label_with_no_name_is_refused() {
    let error = Names::of(&graph(&["1st"], &[]), None).unwrap_err();
    assert_eq!(
        error,
        NamingError::Unnameable {
            kind: Kind::Node,
            label: "1st".to_owned()
        }
    );
}

#[test]
fn a_prefix_with_no_name_is_refused() {
    let error = Names::of(&graph(&["A"], &[]), Some("---")).unwrap_err();
    assert_eq!(error, NamingError::Prefix("---".to_owned()));
}

#[test]
fn a_node_and_an_edge_sharing_a_name_overlap_where_one_namespace_holds_both() {
    let names = Names::of(&graph(&["IMPORTS"], &["imports"]), None).unwrap();
    assert_eq!(
        names.disjoint().unwrap_err(),
        NamingError::Overlap {
            name: "IMPORTS".to_owned(),
            node: "IMPORTS".to_owned(),
            edge: "imports".to_owned(),
        }
    );
    assert!(
        Names::of(&graph(&["Module"], &["imports"]), None)
            .unwrap()
            .disjoint()
            .is_ok()
    );
}

#[test]
fn an_identifier_is_quoted_in_backticks() {
    let names = Names::of(&graph(&["Module"], &[]), None).unwrap();
    assert_eq!(names.node("Module").unwrap().quoted(), "`Module`");
}

#[test]
fn the_mode_is_typed_unless_flat_is_said() {
    assert_eq!(Mode::default(), Mode::Typed);
    assert_eq!("flat".parse::<Mode>().unwrap(), Mode::Flat);
    assert_eq!("typed".parse::<Mode>().unwrap(), Mode::Typed);
    assert!("other".parse::<Mode>().is_err());
    assert_eq!(Mode::Flat.to_string(), "flat");
}

#[test]
fn one_label_is_named_without_the_graph() {
    assert_eq!(
        Ident::of(Kind::Node, "my-file", Some("code")).unwrap().as_str(),
        "CodeMyFile"
    );
    assert_eq!(Ident::of(Kind::Edge, "imports", None).unwrap().as_str(), "IMPORTS");
}

#[test]
fn a_scope_is_a_non_empty_word_of_letters_digits_underscore_and_hyphen() {
    for good in ["a", "repo1", "e-graph", "my_scope", "9lives"] {
        assert_eq!(good.parse::<Scope>().unwrap().as_str(), good);
    }
    for bad in ["", "-a", "a b", "a:b", "a/b", "ü", "a.b"] {
        assert_eq!(
            bad.parse::<Scope>().unwrap_err(),
            NamingError::Scope(bad.to_owned()),
            "{bad:?}"
        );
    }
}
