#![allow(clippy::unwrap_used, reason = "a projection refused is the test failing")]

use engine::{Domain, Reading as Stored, Want};
use kernel::model::view::{Cut, Strategy};

use crate::adapters::RdfAdapter;
use crate::engine::Ontology;
use crate::model::tests::ontologies;
use crate::model::{Entry, Ontologies};
use crate::view::{self, Reading};

#[test]
fn files_are_read_as_bytes() {
    assert_eq!(Ontology::default().reads(), Stored::Bytes);
}

#[test]
fn a_scan_parses_ontology_extensions_only() {
    let domain = Ontology::default();
    let parsed = ["a/b.owl", "c.TTL", "d.jsonld", "e.rdf", "f.ofn", "g.obo"].map(|path| domain.wants(path));
    assert_eq!(parsed, [Want::Parse; 6]);
    let skipped = ["README.md", "h.obo.bak", "h"].map(|path| domain.wants(path));
    assert_eq!(skipped, [Want::Skip; 3]);
}

#[test]
fn the_reading_picks_the_strategy() {
    assert_eq!(view::of(view::Reading::Containment).strategy, Strategy::Containment);
    assert!(matches!(
        view::of(view::Reading::Layers).strategy,
        Strategy::DependencyLayers { ref relations, .. } if relations == &["subclass"]
    ));
    assert_eq!(
        Ontology::default().with_reading(view::Reading::Layers),
        Ontology::default().with_reading(view::Reading::Layers)
    );
}

#[test]
fn both_readings_validate_and_project_with_every_link_accounted() {
    let graph = ontologies(10).graph();
    let totals = [Reading::Containment, Reading::Layers].map(|reading| {
        let view = view::of(reading);
        kernel::validate(&graph, &view).unwrap();
        let projection = kernel::project(&graph, &view, &Cut::default()).unwrap();
        projection.links.iter().map(|l| l.weight.0).sum::<f64>()
    });
    assert!(totals.iter().all(|&total| total > 0.0), "{totals:?}");
}

/// The case the sparql driver's converter was tested on, read by the domain: every one of its checks has its
/// counterpart here, and the one difference is named — a deprecated class is kept and marked, never dropped.
const CONVERTER: &str = r#"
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

fn converter_case() -> (crate::facts::Facts, kernel::model::graph::Graph) {
    let facts = RdfAdapter.read(CONVERTER.as_bytes());
    let graph = Ontologies {
        title: "ex".to_owned(),
        files: vec![Entry {
            path: "ex.ttl".to_owned(),
            hash: "h".to_owned(),
            facts: facts.clone(),
        }],
        cap: 10,
    }
    .graph();
    (facts, graph)
}

fn converter_parent(graph: &kernel::model::graph::Graph, id: &str) -> Option<String> {
    graph.nodes.iter().find(|n| n.id == id).unwrap().parent.clone()
}

#[test]
fn converter_case_subclass_is_containment_first_parent() {
    let (_, graph) = converter_case();
    assert_eq!(
        converter_parent(&graph, "class:http://ex.org/Animal").as_deref(),
        Some("class:http://ex.org/Thing")
    );
    assert_eq!(
        converter_parent(&graph, "class:http://ex.org/Mixed").as_deref(),
        Some("class:http://ex.org/Animal")
    );
    assert_eq!(
        converter_parent(&graph, "class:http://ex.org/Thing").as_deref(),
        Some("ontology:ex.ttl")
    );
}

#[test]
fn converter_case_every_parent_and_restriction_is_an_edge_between_terms() {
    let (facts, graph) = converter_case();
    let edges: Vec<(&str, &str, &str)> = (graph.edges.iter())
        .map(|e| {
            (
                e.from.trim_start_matches("term:http://ex.org/"),
                e.to.trim_start_matches("term:http://ex.org/"),
                e.label.as_str(),
            )
        })
        .collect();
    assert_eq!(
        edges,
        [
            ("Animal", "Thing", "subclass"),
            ("Plant", "Thing", "subclass"),
            ("Mixed", "Animal", "subclass"),
            ("Mixed", "Plant", "subclass"),
            ("Leaf", "Plant", "subclass"),
            ("Old", "Thing", "subclass"),
            ("Leaf", "Plant", "part of"),
        ]
    );
    assert_eq!((facts.restrictions.len(), facts.dropped), (1, 1));
}

#[test]
fn converter_case_keeps_deprecated_marked_and_names_by_label() {
    let (_, graph) = converter_case();
    let old = graph.nodes.iter().find(|n| n.id == "class:http://ex.org/Old").unwrap();
    assert_eq!(old.traits["deprecated"], serde_json::json!(true));
    let name = |id: &str| graph.nodes.iter().find(|n| n.id == id).unwrap().name.clone();
    assert_eq!(name("class:http://ex.org/Thing"), "thing");
    assert_eq!(name("class:http://ex.org/Animal"), "animal");
    assert_eq!(name("class:http://ex.org/Plant"), "Plant");
}

#[test]
fn converter_case_validates_and_projects_under_both_readings() {
    let (_, graph) = converter_case();
    let classes = graph.nodes.iter().filter(|n| n.label == "Class").count();
    let projected = [Reading::Containment, Reading::Layers].map(|reading| {
        let view = view::of(reading);
        kernel::validate(&graph, &view).unwrap();
        kernel::project(&graph, &view, &Cut::default()).unwrap().units.len()
    });
    assert_eq!(classes, 7);
    assert!(projected.iter().all(|&units| units >= classes), "{projected:?}");
}

#[test]
fn the_corpus_cycle_is_found_in_dublin_core() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/resources/domains/ontology/owlapi/dublincore.rdf");
    let facts = RdfAdapter.read(&std::fs::read(path).unwrap());
    let ontologies = Ontologies {
        title: "dc".to_owned(),
        files: vec![Entry {
            path: "dublincore.rdf".to_owned(),
            hash: "h".to_owned(),
            facts,
        }],
        cap: 10,
    };
    let cycles: Vec<Vec<String>> = (crate::rules::run(&ontologies).into_iter())
        .filter(|s| s.kind == "subclass-cycle")
        .map(|s| s.nodes)
        .collect();
    assert_eq!(cycles, [vec!["class:http://purl.org/dc/terms/AgentClass".to_owned()]]);
}

/// The graph a domain emits over `files` (path, bytes), read through its own parse, each source hashed by its bytes.
fn emitted(domain: &Ontology, files: &[(&str, &[u8])]) -> kernel::model::graph::Graph {
    let parsed = (files.iter())
        .map(|(path, bytes)| {
            let source = engine::Source::new(*path, String::from_utf8_lossy(bytes));
            let facts = domain.parse(&source, bytes);
            (source, facts)
        })
        .collect();
    domain
        .emit(engine::Harvest {
            title: "t".to_owned(),
            dirs: vec![String::new()],
            parsed,
            notes: Vec::new(),
        })
        .graph
}

#[cfg(feature = "reason")]
fn kinds(graph: &kernel::model::graph::Graph, kind: &str) -> Vec<String> {
    (graph.signals.iter())
        .filter(|s| s.kind == kind)
        .map(|s| s.id.clone())
        .collect()
}

#[test]
#[cfg(feature = "reason")]
fn reasoning_is_opt_in_and_names_pizzas_empty_classes() {
    let bytes = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/resources/domains/ontology/pizza/pizza.owl"),
    )
    .unwrap();
    let plain = emitted(&Ontology::default(), &[("pizza.owl", &bytes)]);
    let reasoned = emitted(&Ontology::default().with_reason(true), &[("pizza.owl", &bytes)]);
    assert_eq!(kinds(&plain, "unsatisfiable"), Vec::<String>::new());
    assert_eq!(
        kinds(&reasoned, "unsatisfiable"),
        [
            "unsatisfiable:http://www.co-ode.org/ontologies/pizza/pizza.owl#CheeseyVegetableTopping",
            "unsatisfiable:http://www.co-ode.org/ontologies/pizza/pizza.owl#IceCream"
        ]
    );
    assert_eq!(kinds(&reasoned, "unreasoned"), Vec::<String>::new());
    assert_eq!(plain.nodes, reasoned.nodes);
}

#[test]
#[cfg(feature = "reason")]
fn a_file_the_reasoner_cannot_read_keeps_its_facts_and_says_why() {
    let graph = emitted(
        &Ontology::default().with_reason(true),
        &[("o.ofn", b"Prefix(:=<http://e/>)\nOntology(<http://e/o> SubClassOf(:A")],
    );
    assert_eq!(kinds(&graph, "unreasoned"), ["unreasoned:o.ofn"]);
}

#[test]
#[cfg(feature = "reason")]
fn a_class_empty_only_by_an_imported_axiom_is_signalled_once_and_not_without_the_import() {
    let schema: &[u8] = b"@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
<http://e/s> a owl:Ontology . <http://e/A> a owl:Class ; owl:disjointWith <http://e/C> . <http://e/C> a owl:Class .";
    let user: &[u8] =
        b"@prefix owl: <http://www.w3.org/2002/07/owl#> . @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
<http://e/u> a owl:Ontology ; owl:imports <http://e/s> .\n\
<http://e/D> a owl:Class ; rdfs:subClassOf <http://e/A> , <http://e/C> .";
    let domain = Ontology::default().with_reason(true);
    let both = emitted(&domain, &[("s.ttl", schema), ("u.ttl", user)]);
    let alone = emitted(&domain, &[("u.ttl", user)]);
    assert_eq!(kinds(&both, "unsatisfiable"), ["unsatisfiable:http://e/D"]);
    assert_eq!(kinds(&alone, "unsatisfiable"), Vec::<String>::new());
}

#[test]
#[cfg(feature = "reason")]
fn a_closure_whose_files_did_not_change_is_read_from_the_cache_and_a_changed_one_is_reasoned_again() {
    let dir = std::env::temp_dir().join(format!("ontology-engine-cache-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("reason.json");
    let _ = std::fs::remove_file(&cache);
    let empty: &[u8] =
        b"@prefix owl: <http://www.w3.org/2002/07/owl#> . @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
<http://e/o> a owl:Ontology . <http://e/C> a owl:Class ; owl:disjointWith <http://e/D> . <http://e/D> a owl:Class .\n\
<http://e/A> a owl:Class ; rdfs:subClassOf <http://e/C> , <http://e/D> .";
    let domain = Ontology::default().with_reason(true).with_cache(Some(cache.clone()));
    let first = emitted(&domain, &[("o.ttl", empty)]);
    assert_eq!(kinds(&first, "unsatisfiable"), ["unsatisfiable:http://e/A"]);
    assert_eq!(emitted(&domain, &[("o.ttl", empty)]), first);
    let doctored = std::fs::read_to_string(&cache)
        .unwrap()
        .replace("http://e/A", "http://e/Cached");
    std::fs::write(&cache, doctored).unwrap();
    let hit = emitted(&domain, &[("o.ttl", empty)]);
    assert_eq!(kinds(&hit, "unsatisfiable"), ["unsatisfiable:http://e/Cached"]);
    let changed = [empty, b" <http://e/B> a owl:Class ."].concat();
    let miss = emitted(&domain, &[("o.ttl", &changed)]);
    assert_eq!(kinds(&miss, "unsatisfiable"), ["unsatisfiable:http://e/A"]);
}

fn tree(files: &[&str]) -> Ontologies {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/resources/domains/ontology");
    Ontologies {
        title: "shacl".to_owned(),
        files: (files.iter())
            .map(|f| Entry {
                path: (*f).to_owned(),
                hash: "h".to_owned(),
                facts: RdfAdapter.read(&std::fs::read(root.join(f)).unwrap()),
            })
            .collect(),
        cap: 10,
    }
}

fn shacl_signals(ontologies: &Ontologies) -> Vec<(String, Vec<String>)> {
    let found = ontologies.shacl().map(|s| crate::adapters::ShaclAdapter.violations(&s));
    crate::rules::shacl(ontologies, found.as_ref(), &ontologies.graph())
        .into_iter()
        .map(|s| (s.kind, s.nodes))
        .collect()
}

#[test]
fn shapes_and_data_in_one_tree_raise_a_violation_on_the_file_stating_an_undrawn_focus() {
    let both = tree(&[
        "shacl/core/node/qualified-001-shapes.ttl",
        "shacl/core/node/qualified-001-data.ttl",
    ]);
    assert_eq!(
        shacl_signals(&both),
        [(
            "shacl-violation".to_owned(),
            vec!["ontology:shacl/core/node/qualified-001-data.ttl".to_owned()]
        )]
    );
}

#[test]
fn data_without_shapes_is_not_validated() {
    let data = tree(&["shacl/core/node/qualified-001-data.ttl", "pizza/pizza.owl"]);
    assert_eq!(data.shacl(), None);
    assert_eq!(shacl_signals(&data), []);
}

const PREFIXES: &str = "@prefix : <http://x/> . @prefix owl: <http://www.w3.org/2002/07/owl#> . \
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> . @prefix sh: <http://www.w3.org/ns/shacl#> . \
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n";

#[cfg(feature = "reason")]
fn reasoning(reason: bool) -> Ontology {
    Ontology::default().with_reason(reason)
}

#[cfg(not(feature = "reason"))]
fn reasoning(reason: bool) -> Ontology {
    assert!(!reason, "a test that reasons is built with `reason` only");
    Ontology::default()
}

/// Every signal of inline Turtle files, reasoned when asked, after checking the graph holds each signal's node once.
fn signals_of(files: &[&str], reason: bool) -> Vec<kernel::model::graph::Signal> {
    let bodies: Vec<(String, Vec<u8>)> = (files.iter().enumerate())
        .map(|(i, body)| (format!("f{i}.ttl"), format!("{PREFIXES}{body}").into_bytes()))
        .collect();
    let named: Vec<(&str, &[u8])> = bodies.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let graph = emitted(&reasoning(reason), &named);
    let signals = graph.signals.clone();
    let ids: std::collections::HashSet<&str> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    let dangling: Vec<&String> = signals
        .iter()
        .flat_map(|s| &s.nodes)
        .filter(|n| !ids.contains(n.as_str()))
        .collect();
    assert_eq!(dangling, Vec::<&String>::new());
    let unique: std::collections::HashSet<&str> = signals.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        unique.len(),
        signals.len(),
        "{:?}",
        signals.iter().map(|s| &s.id).collect::<Vec<_>>()
    );
    signals
}

#[test]
#[cfg(feature = "reason")]
fn a_cardinality_past_the_cap_is_not_reasoned_and_the_scan_lives() {
    let signals = signals_of(
        &[
            ":p a owl:ObjectProperty . :A a owl:Class ; rdfs:subClassOf [ a owl:Restriction ; owl:onProperty :p ; \
           owl:minCardinality \"1000000\"^^xsd:nonNegativeInteger ] .",
        ],
        true,
    );
    let why: Vec<&str> = signals
        .iter()
        .filter(|s| s.kind == "unreasoned")
        .filter_map(|s| s.message.as_deref())
        .collect();
    assert_eq!(why.len(), 1);
    assert!(why[0].contains("1000000 exceeds the reasoner's cap of 1000"), "{why:?}");
}

#[test]
fn a_deprecated_filler_never_declared_is_drawn_and_signalled() {
    let signals = signals_of(
        &[
            ":D a owl:Class ; rdfs:subClassOf [ a owl:Restriction ; owl:onProperty :p ; owl:someValuesFrom :F ] . \
           :F owl:deprecated true .",
        ],
        false,
    );
    assert!(signals.iter().any(|s| s.id == "deprecated-in-use:http://x/F"));
}

#[test]
fn a_class_in_a_cycle_and_its_own_superclass_is_one_signal() {
    let signals = signals_of(&[":A rdfs:subClassOf :A , :B . :B rdfs:subClassOf :A ."], false);
    let cycles: Vec<&str> = signals
        .iter()
        .filter(|s| s.kind == "subclass-cycle")
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(cycles, ["subclass-cycle:http://x/A"]);
}

#[test]
fn blank_foci_are_counted_and_blank_typed_data_is_validated() {
    let shape = ":C a owl:Class . :S a sh:NodeShape ; sh:targetClass :C ; sh:property [ sh:path :p ; sh:minCount 1 ] .";
    let signals = signals_of(&[shape, "[ a :C ] . [ a :C ] ."], false);
    let found: Vec<&str> = signals
        .iter()
        .filter(|s| s.kind == "shacl-violation")
        .filter_map(|s| s.message.as_deref())
        .collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("(2 results"), "{found:?}");
}
