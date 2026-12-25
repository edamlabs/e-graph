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
        .map(|(file, _)| DlAdapter.unsatisfiable(&[(file, &corpus(file))]).unwrap())
        .collect();
    let expected: Vec<Vec<String>> = cases.iter().map(|(_, oracle_file)| oracle(oracle_file)).collect();
    assert_eq!(found, expected);
}

#[test]
fn dl_rewrites_turtle_and_finds_a_clean_ontology_clean() {
    assert_eq!(
        DlAdapter
            .unsatisfiable(&[("sosa.ttl", &corpus("w3c/sosa.ttl"))])
            .unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        DlAdapter.unsatisfiable(&[("bfo.owl", &corpus("obo/bfo.owl"))]).unwrap(),
        Vec::<String>::new()
    );
}

/// `:B ⊑ :A`, `:A ⊓ :B ⊑ ⊥`: `:B` is empty — in OWL functional syntax.
const FUNCTIONAL: &[u8] =
    b"Prefix(:=<http://e/>)\nOntology(<http://e/o>\nDeclaration(Class(:A))\nDeclaration(Class(:B))\n\
SubClassOf(:B :A)\nDisjointClasses(:A :B)\n)";

#[test]
fn dl_reasons_over_a_syntax_beside_rdf() {
    assert_eq!(
        DlAdapter.unsatisfiable(&[("o.ofn", FUNCTIONAL)]).unwrap(),
        ["http://e/B"]
    );
}

#[test]
fn dl_reasons_over_files_as_one_ontology() {
    let schema =
        b"@prefix owl: <http://www.w3.org/2002/07/owl#> . @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
<http://e/s> a owl:Ontology . <http://e/A> a owl:Class ; owl:disjointWith <http://e/C> .";
    let user = b"@prefix owl: <http://www.w3.org/2002/07/owl#> . @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
<http://e/u> a owl:Ontology ; owl:imports <http://e/s> . <http://e/D> a owl:Class ; rdfs:subClassOf <http://e/A> , <http://e/C> .";
    assert_eq!(
        DlAdapter.unsatisfiable(&[("u.ttl", user)]).unwrap(),
        Vec::<String>::new()
    );
    assert_eq!(
        DlAdapter.unsatisfiable(&[("u.ttl", user), ("s.ttl", schema)]).unwrap(),
        ["http://e/D"]
    );
}

#[test]
fn dl_refuses_a_file_that_does_not_parse_and_names_an_imported_one() {
    let broken: &[u8] = b"Prefix(:=<http://e/>)\nOntology(<http://e/o> SubClassOf(:A";
    assert!(
        DlAdapter
            .unsatisfiable(&[("b.ofn", broken)])
            .is_err_and(|why| !why.starts_with("imports"))
    );
    let through = DlAdapter.unsatisfiable(&[("o.ofn", FUNCTIONAL), ("b.ofn", broken)]);
    assert!(through.is_err_and(|why| why.starts_with("imports b.ofn: ")));
}
