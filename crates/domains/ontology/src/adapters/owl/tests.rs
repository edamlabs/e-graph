#![allow(
    clippy::unwrap_used,
    reason = "a missing corpus file or a refused conversion is the test failing"
)]

use std::collections::BTreeSet;

use horned_owl::io::ParserConfiguration;
use horned_owl::io::rdf::reader::{ConcreteRcRDFOntology, read};
use horned_owl::io::{ofn, omn, owx};
use horned_owl::model::RcStr;
use horned_owl::ontology::component_mapped::RcComponentMappedOntology;
use horned_owl::ontology::set::SetOntology;

use crate::adapters::RdfAdapter;
use crate::adapters::tests::corpus;
use crate::bank;
use crate::facts::Facts;

/// An RDF/XML file written in another syntax by horned-owl: a second reader and a writer stand between the two
/// readings, so the facts they agree on were not read by the same code.
fn convert(syntax: &str, rdfxml: &[u8]) -> Vec<u8> {
    let (rdf, _): (ConcreteRcRDFOntology, _) = read(&mut &rdfxml[..], ParserConfiguration::default().into()).unwrap();
    let set: SetOntology<RcStr> = rdf.into();
    let ontology: RcComponentMappedOntology = set.into();
    match syntax {
        bank::FUNCTIONAL => ofn::writer::write(Vec::new(), &ontology, None).unwrap(),
        bank::MANCHESTER => omn::writer::write(Vec::new(), &ontology, None).unwrap(),
        bank::OWL_XML => owx::writer::write(Vec::new(), &ontology, None).unwrap(),
        other => panic!("no writer for {other}"),
    }
}

type Comparable = (
    BTreeSet<String>,
    BTreeSet<(String, String)>,
    BTreeSet<(String, String, String)>,
    BTreeSet<String>,
    BTreeSet<String>,
);

fn comparable(facts: &Facts) -> Comparable {
    (
        facts.classes.iter().cloned().collect(),
        facts.supers.iter().cloned().collect(),
        (facts.restrictions.iter())
            .map(|r| (r.class.clone(), r.property.clone(), r.filler.clone()))
            .collect(),
        facts.deprecated.iter().cloned().collect(),
        facts.imports.iter().cloned().collect(),
    )
}

#[test]
fn every_syntax_reads_to_the_facts_of_the_rdf_form() {
    let files = [
        "pizza/pizza.owl",
        "owlapi/koala.owl",
        "obo/bfo.owl",
        "obo/ro.owl",
        "w3c/skos.rdf",
    ];
    let wrong: Vec<String> = files
        .iter()
        .flat_map(|file| {
            let rdf = corpus(file);
            let expected = comparable(&RdfAdapter.read(&rdf));
            [bank::FUNCTIONAL, bank::MANCHESTER, bank::OWL_XML]
                .into_iter()
                .filter_map(|syntax| {
                    let facts = RdfAdapter.read(&convert(syntax, &rdf));
                    (facts.error.is_some() || comparable(&facts) != expected).then(|| format!("{file} as {syntax}"))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn the_files_the_sniff_called_foreign_are_read_without_error() {
    let files = [
        "owlapi/obo/simple.owl",
        "owlapi/primer.functionalsyntax.txt",
        "owlapi/imports/thesubont.omn",
        "owlapi/owlxml_anonloop.owx",
        "owlapi/obo/simplego.obo",
        "obo/pato.obo",
    ];
    let wrong: Vec<_> = files
        .iter()
        .map(|file| (file, RdfAdapter.read(&corpus(file))))
        .filter(|(_, facts)| facts.error.is_some() || facts.classes.is_empty())
        .map(|(file, facts)| (file, facts.error))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn functional_syntax_gives_the_ontology_its_imports_and_its_superclasses() {
    let facts = RdfAdapter.read(&corpus("owlapi/obo/simple.owl"));
    assert_eq!(facts.ontology.as_deref(), Some("http://example.org/"));
    assert_eq!(
        facts.supers,
        [(
            "http://www.example.org/#a".to_owned(),
            "http://www.example.org/#b".to_owned()
        )]
    );
    let manchester = RdfAdapter.read(&corpus("owlapi/imports/thesubont.omn"));
    assert_eq!(manchester.imports, ["http://owlapitestontologies.com/thesuperont"]);
    assert_eq!(manchester.supers.len(), 1);
}

#[test]
fn obo_reads_restrictions_labels_and_obsolescence() {
    let facts = RdfAdapter.read(&corpus("owlapi/obo/import_test_main.obo"));
    assert!(facts.error.is_none(), "{:?}", facts.error);
    assert_eq!(
        (facts.restrictions.iter())
            .map(|r| (r.class.as_str(), r.filler.as_str()))
            .collect::<Vec<_>>(),
        [(
            "http://purl.obolibrary.org/obo/TEST_1",
            "http://purl.obolibrary.org/obo/TEST_2"
        )]
    );
    assert!(facts.labels.iter().any(|(_, label)| label == "nucleus"));
    let obsolete = RdfAdapter.read(&corpus("owlapi/obo/obsolete_term_test.obo"));
    assert_ne!(obsolete.deprecated.len(), 0);
}

#[test]
fn obo_reads_go_to_the_counts_of_its_owl_form() {
    let facts = RdfAdapter.read(&corpus("obo/go-basic.obo"));
    assert!(facts.error.is_none(), "{:?}", facts.error);
    assert_eq!(
        (
            facts.classes.len(),
            facts.supers.len(),
            facts.restrictions.len(),
            facts.deprecated.len()
        ),
        (51_986, 57_456, 14_040, 13_894)
    );
}

#[test]
fn a_fault_keeps_what_came_before_it_in_every_syntax() {
    let cases: [(&[u8], &str); 4] = [
        (
            b"Prefix(:=<http://x/>)\nOntology(<http://x/o>\nDeclaration(Class(:a))\nSubClassOf(:a",
            "http://x/a",
        ),
        (
            b"Prefix: : <http://x/>\nOntology: <http://x/o>\nClass: a\nClass: b\n  SubClassOf: ???",
            "http://x/a",
        ),
        (
            b"<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\" ontologyIRI=\"http://x/o\">\
              <Declaration><Class IRI=\"http://x/a\"/></Declaration><SubClassOf><Class",
            "http://x/a",
        ),
        (
            b"format-version: 1.2\nontology: o\n\n[Term]\nid: X:1\n\n[Term]\nid: X:2\nis_a: ???",
            "http://purl.obolibrary.org/obo/X_1",
        ),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .map(|(bytes, class)| (RdfAdapter.read(bytes), class))
        .filter(|(facts, class)| facts.error.is_none() || !facts.classes.iter().any(|c| c == **class))
        .map(|(facts, _)| facts)
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}
