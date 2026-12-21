//! The ingest race over the engines' own loaders: Oxigraph's bulk loader over a file (by default), Fuseki's
//! `tdb.tdbloader` and `QLever`'s index build (Docker: `make sparql-test`), each read back equal to the document.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::fs;
use std::path::{Path, PathBuf};

use arms::ingest::Verified;
use arms::sparql::ingest::{Load, Race};
use kernel::model::graph::Graph;
use port::scope::Scope;
use sparql::bank::Engine;

fn typed() -> Graph {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/drivers/typed.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

fn work(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sparql-native-{name}"));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn oxigraph_reads_back_the_document_whichever_way_it_was_loaded() {
    let graph = typed();
    for load in [Load::Current, Load::Native, Load::Insert] {
        let dir = work(&format!("oxigraph-{load:?}"));
        let race = Race {
            graph: &graph,
            scope: scope("alpha"),
            work: &dir,
            full: true,
        };
        let measured = race.run(Engine::Oxigraph, load).unwrap();
        assert_eq!(measured.verified, Verified::Equal, "{load:?}");
    }
}

#[test]
#[ignore = "needs docker and the pinned Fuseki image; make sparql-test"]
fn fuseki_reads_back_the_document_whichever_way_it_was_loaded() {
    let graph = typed();
    for load in [Load::Current, Load::Native] {
        let dir = work(&format!("fuseki-{load:?}"));
        let race = Race {
            graph: &graph,
            scope: scope("alpha"),
            work: &dir,
            full: true,
        };
        assert_eq!(
            race.run(Engine::Fuseki, load).unwrap().verified,
            Verified::Equal,
            "{load:?}"
        );
    }
}

#[test]
#[ignore = "needs docker and the QLever image; make sparql-test"]
fn qlever_reads_back_the_document_its_index_was_built_from() {
    let dir = work("qlever");
    let race = Race {
        graph: &typed(),
        scope: scope("alpha"),
        work: &dir,
        full: true,
    };
    assert_eq!(
        race.run(Engine::Qlever, Load::Native).unwrap().verified,
        Verified::Equal
    );
}
