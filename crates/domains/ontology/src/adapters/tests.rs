#![allow(clippy::unwrap_used, reason = "a missing corpus file is the test failing")]

use std::path::PathBuf;

use oxrdfio::RdfFormat;

use crate::adapters::{DlAdapter, RdfAdapter, ShaclAdapter, Syntax};

fn corpus(path: &str) -> Vec<u8> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/domains/ontology");
    std::fs::read(root.join(path)).unwrap()
}

#[test]
fn sniff_reads_the_syntax_from_the_bytes_not_the_extension() {
    let cases: [(&[u8], Syntax); 8] = [
        (
            b"<?xml version=\"1.0\"?>\n<rdf:RDF xmlns:rdf=\"x\">",
            Syntax::Rdf(RdfFormat::RdfXml),
        ),
        (b"@prefix : <http://x/> .", Syntax::Rdf(RdfFormat::Turtle)),
        (b"\xEF\xBB\xBF@prefix : <http://x/> .", Syntax::Rdf(RdfFormat::Turtle)),
        (
            b"Prefix(:=<http://x/>)\nOntology(<http://x/>)",
            Syntax::Foreign("OWL functional syntax"),
        ),
        (b"Prefix: : <http://x/>", Syntax::Foreign("Manchester syntax")),
        (b"format-version: 1.2", Syntax::Foreign("OBO")),
        (b"ontology: go\nimport: x", Syntax::Foreign("OBO")),
        (
            b"<?xml version=\"1.0\"?>\n<Ontology xmlns=\"http://www.w3.org/2002/07/owl#\">",
            Syntax::Foreign("OWL/XML"),
        ),
    ];
    let wrong: Vec<_> = cases
        .iter()
        .filter(|(bytes, syntax)| RdfAdapter::sniff(bytes) != *syntax)
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(matches!(
        RdfAdapter::sniff(b"{\"@context\": {}}"),
        Syntax::Rdf(RdfFormat::JsonLd { .. })
    ));
}

#[test]
fn files_whose_extension_lies_are_read_by_their_bytes() {
    let turtle_in_rdf = RdfAdapter.read(&corpus("owlapi/primer.turtle.rdf"));
    assert!(
        turtle_in_rdf.error.as_deref().unwrap().contains("line 84"),
        "the primer's own Turtle fault, read as Turtle"
    );
    assert_ne!(turtle_in_rdf.classes.len(), 0);
    let functional_in_owl = RdfAdapter.read(&corpus("owlapi/obo/simple.owl"));
    assert_eq!(
        functional_in_owl.error.as_deref(),
        Some("OWL functional syntax: not read as RDF")
    );
}

#[test]
fn a_bom_before_turtle_is_skipped() {
    let facts = RdfAdapter.read(&corpus("owlapi/ttl-with-bom.ttl"));
    assert!(facts.error.is_none(), "{:?}", facts.error);
    assert!(facts.triples > 0);
}

#[test]
fn pizza_reads_as_the_converter_counted_it() {
    let facts = RdfAdapter.read(&corpus("pizza/pizza.owl"));
    assert!(facts.error.is_none());
    assert_eq!(facts.triples, 1944);
    assert_eq!(facts.classes.len(), 99);
    assert_eq!(facts.restrictions.len(), 147);
    assert_eq!(facts.dropped, 28);
    assert_eq!(
        facts.ontology.as_deref(),
        Some("http://www.co-ode.org/ontologies/pizza")
    );
}

#[test]
fn bfo_classes_and_named_superclasses_match_the_oracle_s_asserted_pairs() {
    let facts = RdfAdapter.read(&corpus("obo/bfo.owl"));
    let oracle = String::from_utf8(corpus("oracle/bfo.hermit.subclass.tsv")).unwrap();
    let thing = "<http://www.w3.org/2002/07/owl#Thing>";
    let expected: std::collections::BTreeSet<(String, String)> = (oracle.lines().skip(1))
        .filter_map(|l| l.split_once('\t'))
        .filter(|(_, sup)| *sup != thing)
        .map(|(sub, sup)| {
            (
                sub.trim_matches(['<', '>']).to_owned(),
                sup.trim_matches(['<', '>']).to_owned(),
            )
        })
        .collect();
    let read: std::collections::BTreeSet<(String, String)> = facts
        .supers
        .iter()
        .filter(|(_, sup)| format!("<{sup}>") != thing)
        .cloned()
        .collect();
    assert_eq!(read, expected);
}

#[test]
fn deprecated_terms_and_labels_are_kept() {
    let facts = RdfAdapter.read(&corpus("owlapi/Deprecated.rdf"));
    assert_ne!(facts.deprecated.len(), 0);
    let go = RdfAdapter.read(&corpus("obo/bfo.owl"));
    assert!(go.labels.iter().any(|(_, label)| label == "entity"));
}

#[test]
fn individuals_are_typed_by_their_named_class_never_by_a_vocabulary_type() {
    let facts = RdfAdapter.read(&corpus("owlapi/koala.owl"));
    assert_ne!(facts.individuals.len(), 0);
    assert!(
        facts
            .individuals
            .iter()
            .all(|(_, class)| !class.starts_with("http://www.w3.org/2002/07/owl#"))
    );
}

#[test]
fn imports_and_property_domains_are_read() {
    let ro = RdfAdapter.read(&corpus("obo/ro.owl"));
    assert_ne!(ro.properties.len(), 0);
    let ssn = RdfAdapter.read(&corpus("w3c/ssn.ttl"));
    assert!(ssn.imports.iter().any(|iri| iri.contains("sosa")));
}

#[test]
fn a_syntax_error_keeps_what_came_before_it() {
    let facts = RdfAdapter.read(b"@prefix : <http://x/> .\n:a a <http://www.w3.org/2002/07/owl#Class> .\n:b :c");
    assert!(facts.error.is_some());
    assert_eq!(facts.classes, ["http://x/a"]);
}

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

fn split(case: &str) -> String {
    ["shapes", "data"]
        .into_iter()
        .flat_map(|part| RdfAdapter::statements(&corpus(&format!("shacl/core/{case}-{part}.ttl")), part))
        .fold(String::new(), |mut text, triple| {
            text.push_str(&triple.to_string());
            text.push_str(" .\n");
            text
        })
}

#[test]
fn shapes_and_data_keep_their_statements_and_a_bare_tbox_does_not() {
    let shapes = RdfAdapter.read(&corpus("shacl/core/node/qualified-001-shapes.ttl"));
    let data = RdfAdapter.read(&corpus("shacl/core/node/qualified-001-data.ttl"));
    let tbox = RdfAdapter.read(&corpus("obo/bfo.owl"));
    assert_eq!((shapes.shapes, data.shapes, tbox.shapes), (true, false, false));
    assert_eq!(shapes.individuals.len(), 0);
    let kept = [&shapes, &data, &tbox].map(|f| f.statements.is_some());
    assert_eq!(kept, [true, true, false]);
}

#[test]
fn shacl_finds_what_the_w3c_suite_expects() {
    let found = |case: &str| -> Vec<(String, String)> {
        ShaclAdapter
            .violations(&split(case))
            .unwrap()
            .into_iter()
            .map(|v| (v.focus, v.component.rsplit('#').next().unwrap().to_owned()))
            .collect()
    };
    let ex = |name: &str| format!("http://example.org/shacl-test/{name}");
    assert_eq!(
        found("node/qualified-001"),
        [(ex("i"), "ClassConstraintComponent".to_owned())]
    );
    assert_eq!(
        found("node/xone-duplicate"),
        [
            (ex("i"), "XoneConstraintComponent".to_owned()),
            (ex("j"), "XoneConstraintComponent".to_owned())
        ]
    );
    assert_eq!(found("property/uniqueLang-002"), []);
}

#[test]
fn statements_name_blank_nodes_the_same_on_every_read() {
    let bytes = corpus("pizza/pizza.owl");
    let blanks = |prefix: &str| -> Vec<String> {
        RdfAdapter::statements(&bytes, prefix)
            .iter()
            .filter_map(|t| match &t.subject {
                oxrdf::NamedOrBlankNode::BlankNode(b) => Some(b.as_str().to_owned()),
                oxrdf::NamedOrBlankNode::NamedNode(_) => None,
            })
            .collect()
    };
    assert_eq!(blanks("f0"), blanks("f0"));
    assert_ne!(blanks("f0").len(), 0);
    assert!(blanks("f3").iter().all(|b| b.starts_with("f3b")));
}
