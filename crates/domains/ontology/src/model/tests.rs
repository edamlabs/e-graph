#![allow(clippy::unwrap_used, reason = "a missing node is the test failing")]

use kernel::model::graph::{Graph, Node};
use serde_json::json;

use crate::facts::{Facts, Kind, Property, Restriction};
use crate::model::{Entry, Ontologies};

const X: &str = "http://x/";

fn iri(name: &str) -> String {
    format!("{X}{name}")
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (iri(a), iri(b))).collect()
}

pub(crate) fn ontologies(cap: usize) -> Ontologies {
    let core = Facts {
        ontology: Some(iri("core")),
        classes: ["Animal", "Dog", "Cat", "Pet", "Bone", "Old"].map(iri).to_vec(),
        supers: pairs(&[("Dog", "Animal"), ("Dog", "Pet"), ("Cat", "Animal")]),
        restrictions: vec![Restriction {
            class: iri("Dog"),
            property: iri("chews"),
            filler: iri("Bone"),
        }],
        properties: vec![
            Property {
                iri: iri("chews"),
                kind: Kind::Object,
                domain: Some(iri("Dog")),
            },
            Property {
                iri: iri("note"),
                kind: Kind::Annotation,
                domain: None,
            },
        ],
        individuals: pairs(&[("rex", "Dog"), ("fido", "Dog"), ("rex", "Pet"), ("tom", "Cat")]),
        labels: vec![(iri("Dog"), "dog".to_owned())],
        deprecated: vec![iri("Old")],
        triples: 40,
        ..Facts::default()
    };
    let more = Facts {
        imports: vec![iri("core")],
        classes: ["Puppy", "Dog"].map(iri).to_vec(),
        supers: pairs(&[("Puppy", "Dog")]),
        triples: 3,
        ..Facts::default()
    };
    Ontologies {
        title: "zoo".to_owned(),
        files: vec![
            Entry {
                path: "core.ttl".to_owned(),
                hash: "h1".to_owned(),
                facts: core,
            },
            Entry {
                path: "sub/more.owl".to_owned(),
                hash: "h2".to_owned(),
                facts: more,
            },
        ],
        cap,
    }
}

fn node<'a>(graph: &'a Graph, id: &str) -> &'a Node {
    graph.nodes.iter().find(|n| n.id == id).unwrap()
}

fn edges(graph: &Graph, label: &str) -> Vec<(String, String)> {
    (graph.edges.iter())
        .filter(|e| e.label == label)
        .map(|e| (e.from.clone(), e.to.clone()))
        .collect()
}

#[test]
fn a_class_nests_under_its_primary_superclass_and_holds_its_term() {
    let graph = ontologies(10).graph();
    assert_eq!(
        node(&graph, "class:http://x/Dog").parent.as_deref(),
        Some("class:http://x/Animal")
    );
    assert_eq!(
        node(&graph, "class:http://x/Animal").parent.as_deref(),
        Some("ontology:core.ttl")
    );
    assert_eq!(
        node(&graph, "term:http://x/Dog").parent.as_deref(),
        Some("class:http://x/Dog")
    );
    assert_eq!(node(&graph, "class:http://x/Dog").name, "dog");
    assert_eq!(
        node(&graph, "class:http://x/Puppy").parent.as_deref(),
        Some("class:http://x/Dog")
    );
}

#[test]
fn a_class_belongs_to_the_first_file_naming_it() {
    let graph = ontologies(10).graph();
    assert_eq!(graph.nodes.iter().filter(|n| n.id == "class:http://x/Dog").count(), 1);
}

#[test]
fn every_named_superclass_is_a_subclass_edge_between_terms() {
    let graph = ontologies(10).graph();
    let subclass = edges(&graph, "subclass");
    let missing: Vec<_> = [("Dog", "Animal"), ("Dog", "Pet"), ("Cat", "Animal"), ("Puppy", "Dog")]
        .into_iter()
        .filter(|(a, b)| !subclass.contains(&(format!("term:{X}{a}"), format!("term:{X}{b}"))))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(subclass.len(), 4);
}

#[test]
fn a_restriction_is_an_edge_named_by_its_property() {
    let graph = ontologies(10).graph();
    assert_eq!(
        edges(&graph, "chews"),
        [(format!("term:{X}Dog"), format!("term:{X}Bone"))]
    );
}

#[test]
fn imports_join_the_ontologies() {
    let graph = ontologies(10).graph();
    assert_eq!(
        edges(&graph, "imports"),
        [("ontology:sub/more.owl".to_owned(), "ontology:core.ttl".to_owned())]
    );
}

#[test]
fn properties_hang_from_their_domain_or_their_ontology() {
    let graph = ontologies(10).graph();
    assert_eq!(
        node(&graph, "property:http://x/chews").parent.as_deref(),
        Some("term:http://x/Dog")
    );
    assert_eq!(
        node(&graph, "property:http://x/note").parent.as_deref(),
        Some("properties:core.ttl")
    );
    assert_eq!(
        node(&graph, "property:http://x/note").traits["kind"],
        json!("annotation")
    );
}

#[test]
fn individuals_are_elements_of_their_first_class_and_past_the_cap_a_count() {
    let graph = ontologies(10).graph();
    assert_eq!(
        node(&graph, "individual:http://x/rex").parent.as_deref(),
        Some("term:http://x/Dog")
    );
    assert_eq!(
        edges(&graph, "type"),
        [(format!("individual:{X}rex"), format!("term:{X}Pet"))]
    );
    let capped = ontologies(1).graph();
    assert!(capped.nodes.iter().all(|n| n.id != "individual:http://x/fido"));
    assert_eq!(node(&capped, "term:http://x/Dog").traits["hidden"], json!(1));
}

#[test]
fn deprecated_classes_are_kept_and_marked() {
    let graph = ontologies(10).graph();
    assert_eq!(node(&graph, "class:http://x/Old").traits["deprecated"], json!(true));
}

#[test]
fn ids_escape_what_the_core_reserves() {
    let mut ontologies = ontologies(10);
    ontologies.files[0].facts.classes.push("http://x/a#b".to_owned());
    let graph = ontologies.graph();
    assert!(graph.nodes.iter().any(|n| n.id == "class:http://x/a%23b"));
}

#[test]
fn a_file_reasons_with_its_imports_inside_the_tree_transitively_and_nothing_outside() {
    let file = |path: &str, ontology: &str, imports: &[&str]| Entry {
        path: path.to_owned(),
        hash: "h".to_owned(),
        facts: Facts {
            ontology: Some(iri(ontology)),
            imports: imports.iter().map(|i| iri(i)).collect(),
            ..Facts::default()
        },
    };
    let tree = Ontologies {
        title: "t".to_owned(),
        files: vec![
            file("a.ttl", "a", &["b", "outside"]),
            file("b.ttl", "b", &["c"]),
            file("c.ttl", "c", &["a"]),
            file("d.ttl", "d", &[]),
        ],
        cap: 10,
    };
    assert_eq!(tree.closures(), [vec![0, 1, 2], vec![1, 0, 2], vec![2, 0, 1], vec![3]]);
}
