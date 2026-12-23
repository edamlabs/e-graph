#![allow(clippy::unwrap_used, reason = "a missing corpus file is the test failing")]

use crate::adapters::dl::DlAdapter;
use crate::adapters::tests::corpus;

fn oracle(name: &str) -> Vec<String> {
    String::from_utf8(corpus(&format!("oracle/{name}")))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn dl_unsatisfiable_equals_the_hermit_oracle_on_pizza_and_koala() {
    let cases = [
        ("pizza/pizza.owl", "pizza.hermit.unsat.tsv"),
        ("owlapi/koala.owl", "koala.hermit.unsat.tsv"),
    ];
    let found: Vec<Vec<String>> = cases
        .iter()
        .map(|(file, _)| DlAdapter.unsatisfiable(&corpus(file)).unwrap())
        .collect();
    let expected: Vec<Vec<String>> = cases.iter().map(|(_, oracle_file)| oracle(oracle_file)).collect();
    assert_eq!(found, expected);
}

#[test]
fn dl_rewrites_turtle_and_finds_a_clean_ontology_clean() {
    assert_eq!(
        DlAdapter.unsatisfiable(&corpus("w3c/sosa.ttl")).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        DlAdapter.unsatisfiable(&corpus("obo/bfo.owl")).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn dl_refuses_a_syntax_it_cannot_read() {
    let refused = DlAdapter.unsatisfiable(b"Prefix(:=<http://e/>)\nOntology(<http://e/o>)");
    assert!(refused.is_err_and(|e| e.starts_with("OWL functional")));
}
