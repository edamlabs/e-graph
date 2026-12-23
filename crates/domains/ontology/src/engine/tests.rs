#![allow(clippy::unwrap_used, reason = "a projection refused is the test failing")]

use engine::{Domain, Reading as Stored, Want};
use kernel::model::view::{Cut, Strategy};

use crate::engine::Ontology;
use crate::model::tests::ontologies;
use crate::view::{self, Reading};

#[test]
fn files_are_read_as_bytes() {
    assert_eq!(Ontology::default().reads(), Stored::Bytes);
}

#[test]
fn a_scan_parses_ontology_extensions_only() {
    let domain = Ontology::default();
    let parsed = ["a/b.owl", "c.TTL", "d.jsonld", "e.rdf", "f.ofn"].map(|path| domain.wants(path));
    assert_eq!(parsed, [Want::Parse; 5]);
    let skipped = ["README.md", "g.obo", "h"].map(|path| domain.wants(path));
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
