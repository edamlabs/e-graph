//! The ingest race of the Cypher family: a server's own importer, timed and checked against the document.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::fs;
use std::path::{Path, PathBuf};

use arms::ingest::{Load, Race, Verified};
use cypher::model::Engine;
use kernel::model::graph::Graph;
use port::scope::Scope;

fn typed() -> Graph {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/drivers/typed.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

#[tokio::test]
#[ignore = "needs docker and the pinned Neo4j image; make drivers-test"]
async fn neo4j_offline_import_reads_back_the_document() {
    let work = tempfile_dir("neo4j-live");
    let mut graph = typed();
    "back\\slash\ttab".clone_into(&mut graph.nodes[3].name);
    let race = Race {
        graph: &graph,
        scope: scope("alpha"),
        work: &work,
        threads: 2,
        full: true,
    };
    assert_eq!(
        race.run(Engine::Neo4j, Load::Native).await.unwrap().verified,
        Verified::Equal
    );
    fs::remove_dir_all(work).unwrap();
}

/// A directory of the test's own under the system's, emptied first.
fn tempfile_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("egraph-ingest-{}-{name}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).unwrap();
    dir
}
