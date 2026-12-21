//! An ontology as a graph: containment from `rdfs:subClassOf`, restrictions as typed edges, and the core accepts it.

#![allow(clippy::unwrap_used, reason = "a failed parse is the test failing")]

use egraph_core::model::view::{Cut, View};
use egraph_core::{project, validate};
use egraph_sparql::ontology::{Converted, convert};
use oxigraph::io::RdfFormat;

const TURTLE: &str = r#"
@prefix : <http://ex.org/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

:partOf a owl:ObjectProperty ; rdfs:label "part of" .
:Thing a owl:Class ; rdfs:label "thing" .
:Animal a owl:Class ; rdfs:label "animal" ; rdfs:subClassOf :Thing .
:Plant a owl:Class ; rdfs:subClassOf :Thing .
:Mixed a owl:Class ; rdfs:subClassOf :Animal, :Plant .
:Leaf a owl:Class ; rdfs:subClassOf :Plant , [ a owl:Restriction ; owl:onProperty :partOf ; owl:someValuesFrom :Plant ] .
:Odd a owl:Class ; rdfs:subClassOf [ owl:intersectionOf ( :Animal :Plant ) ] .
:Old a owl:Class ; owl:deprecated true ; rdfs:subClassOf :Thing .
"#;

fn converted() -> Converted {
    convert(TURTLE.as_bytes(), RdfFormat::Turtle).unwrap()
}

fn parent(done: &Converted, name: &str) -> Option<String> {
    done.graph
        .nodes
        .iter()
        .find(|n| n.id == format!("http://ex.org/{name}"))
        .unwrap()
        .parent
        .clone()
}

#[test]
fn ontology_subclass_is_containment_first_parent() {
    let done = converted();
    assert_eq!(parent(&done, "Animal").as_deref(), Some("http://ex.org/Thing"));
    assert_eq!(parent(&done, "Mixed").as_deref(), Some("http://ex.org/Animal"));
    assert_eq!(parent(&done, "Thing"), None);
    assert_eq!(done.multiple, 1);
}

#[test]
fn ontology_other_parents_and_restrictions_are_edges() {
    let done = converted();
    let edges: Vec<(&str, &str, &str)> = done
        .graph
        .edges
        .iter()
        .map(|e| {
            (
                e.from.trim_start_matches("http://ex.org/"),
                e.to.trim_start_matches("http://ex.org/"),
                e.label.as_str(),
            )
        })
        .collect();
    assert_eq!(edges, [("Mixed", "Plant", "subclass"), ("Leaf", "Plant", "part of")]);
    assert_eq!((done.restrictions, done.dropped), (1, 1));
}

#[test]
fn ontology_skips_deprecated_and_names_by_label() {
    let done = converted();
    assert_eq!(done.deprecated, 1);
    assert!(done.graph.nodes.iter().all(|n| !n.id.ends_with("/Old")));
    let names: Vec<&str> = done.graph.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names[..2], ["thing", "animal"]);
    assert!(names.contains(&"Plant"));
}

#[test]
fn ontology_validates_and_projects() {
    let done = converted();
    let view: View = serde_json::from_value(done.view).unwrap();
    validate(&done.graph, &view).unwrap();
    let projection = project(&done.graph, &view, &Cut::default()).unwrap();
    assert_eq!(projection.containers.len(), done.graph.nodes.len());
}
