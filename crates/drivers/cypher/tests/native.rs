//! The engines' own importers: the files a driver stages for them, the dataset reader that feeds them, and the counts
//! that say what an import wrote. Ladybug's `COPY` is its native path and runs by default; the servers' importers
//! are the ignored tests of `tests/typed.rs`' kind, behind `make drivers-test`.

#![allow(clippy::unwrap_used, reason = "a failed write or lookup is the test failing")]

use std::fs;
use std::path::{Path, PathBuf};

use egraph_core::model::graph::Graph;
use egraph_cypher::bank::admin::AdminFile;
use egraph_cypher::bank::docker;
use egraph_cypher::counts::Counts;
use egraph_cypher::docker::Container;
use egraph_cypher::error::Error;
use egraph_cypher::graphalytics::Dataset;
use egraph_cypher::ingest::{Load, Race, Verified};
use egraph_cypher::mapping::Mapping;
use egraph_cypher::model::{Dialect, Engine};
use egraph_cypher::native::{memgraph, neo4j};
use egraph_cypher::provider::Provider;
use egraph_naming::{Mode, Scope};

fn resource(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn typed() -> Graph {
    serde_json::from_str(&fs::read_to_string(resource("../../../tests/resources/drivers/typed.json")).unwrap()).unwrap()
}

/// The fixture without the one name that holds a line break, which `LOAD CSV` cannot keep, and a name with a backslash
/// and a tab in its place: neither is an escape in a quoted CSV field.
fn single_lines() -> Graph {
    let mut graph = typed();
    graph
        .nodes
        .iter_mut()
        .for_each(|node| node.name = node.name.replace('\n', " "));
    "back\\slash\ttab".clone_into(&mut graph.nodes[3].name);
    graph
}

fn alpha() -> Mapping {
    Mapping {
        scope: Some("alpha".parse::<Scope>().unwrap()),
        ..Mapping::default()
    }
}

fn scope(name: &str) -> Scope {
    name.parse().unwrap()
}

fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path).unwrap().lines().map(str::to_owned).collect()
}

#[test]
fn dataset_reads_the_label_and_type_sidecars() {
    let dataset = Dataset::read(&resource("tests/resources/tiny-typed")).unwrap();
    let nodes: Vec<_> = dataset
        .graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node.label.as_str(), node.name.as_str()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("1", "Person", "person:10"),
            ("2", "Person", "person:11"),
            ("3", "Tag", "tag:7"),
            ("4", "Post", "post:9"),
        ]
    );
    let edges: Vec<_> = dataset.graph.edges.iter().map(|edge| edge.label.as_str()).collect();
    assert_eq!(edges, ["knows", "knows", "hasInterest", "hasCreator"]);
}

#[test]
fn dataset_without_sidecars_stays_one_label_and_one_type() {
    let dataset = Dataset::read(&resource("tests/resources/tiny")).unwrap();
    assert!(
        dataset
            .graph
            .nodes
            .iter()
            .all(|node| node.label == "Vertex" && node.name == node.id)
    );
    assert!(dataset.graph.edges.iter().all(|edge| edge.label == "EDGE"));
}

#[test]
fn counts_say_how_many_of_each_label_and_type() {
    let counts = Counts::of(&alpha(), &typed()).unwrap();
    assert_eq!(
        counts.nodes.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        [("DataClass", 1), ("File", 2), ("Function", 2), ("Module", 2)]
    );
    assert_eq!(
        counts.edges.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>(),
        [("CALLS", 3), ("DEFINED_IN", 2), ("IMPORTS", 3)]
    );
}

#[test]
fn neo4j_stages_one_nodes_file_and_one_relationships_file() {
    let dir = tempfile_dir("neo4j-stage");
    let staged = neo4j::stage(&alpha(), &typed(), &dir).unwrap();
    assert_eq!((staged.nodes, staged.edges), (7, 8));
    let nodes = fs::read_to_string(dir.join(AdminFile::Nodes.name())).unwrap();
    let mut rows = nodes.lines();
    assert_eq!(
        rows.next(),
        Some("id:ID,scope,label,name,parent,metrics,props,source,traits,:LABEL")
    );
    assert_eq!(
        rows.next(),
        Some("\"m1\",\"alpha\",\"Module\",\"core \"\"quoted\"\"\",,\"{\"\"loc\"\":10.0}\",,,\"{}\",\"EGraph;Module\"")
    );
    // ### A name with a line break stays one quoted field across two lines; an empty name is a quoted empty string.
    assert!(nodes.contains("\"line\nbreak.rs\""));
    assert!(nodes.contains("\"f2\",\"alpha\",\"Function\",\"\",\"a/ü.rs\","));
    let relationships = lines(&dir.join(AdminFile::Relationships.name()));
    assert_eq!(relationships[0], ":START_ID,:END_ID,:TYPE,label,weight:double,props");
    assert_eq!(relationships[1], "\"m1\",\"m2\",\"IMPORTS\",\"imports\",\"1\",");
    assert_eq!(
        relationships[2],
        "\"m2\",\"m1\",\"IMPORTS\",\"imports\",\"2.5\",\"{\"\"line\"\":3}\""
    );
    assert_eq!(relationships.len(), 9);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn neo4j_refuses_flat_and_a_scope_less_ingest() {
    let dir = tempfile_dir("neo4j-flat");
    assert!(matches!(
        neo4j::stage(&Mapping::new(Mode::Flat), &typed(), &dir),
        Err(Error::Flat)
    ));
    assert!(matches!(
        neo4j::stage(&Mapping::default(), &typed(), &dir),
        Err(Error::NoScope)
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn memgraph_stages_a_file_per_label_and_per_group() {
    let dir = tempfile_dir("memgraph-stage");
    let staged = memgraph::stage(&alpha(), &single_lines(), &dir).unwrap();
    let labels: Vec<_> = staged.nodes.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["DataClass", "File", "Function", "Module"]);
    let groups: Vec<_> = staged
        .edges
        .iter()
        .map(|group| (group.kind.as_str(), group.from.as_str(), group.to.as_str()))
        .collect();
    assert_eq!(
        groups,
        [
            ("CALLS", "Function", "Function"),
            ("DEFINED_IN", "DataClass", "File"),
            ("DEFINED_IN", "Function", "DataClass"),
            ("IMPORTS", "File", "Module"),
            ("IMPORTS", "Module", "Module"),
        ]
    );
    let module = lines(&staged.nodes[3].1);
    assert_eq!(module[0], "id,label,name,parent,metrics,props,source,traits");
    assert_eq!(
        module[1],
        "\"m1\",\"Module\",\"core \"\"quoted\"\"\",\\N,\"{\"\"loc\"\":10.0}\",\\N,\\N,\"{}\""
    );
    let calls = lines(&staged.edges[0].path);
    assert_eq!(calls[0], "from,to,label,weight,props");
    assert_eq!(calls[1], "\"f1\",\"f2\",\"calls\",\"2\",\\N");
    assert_eq!(calls.len(), 4);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn memgraph_refuses_a_value_that_would_read_as_absent() {
    let dir = tempfile_dir("memgraph-absent");
    let mut graph = typed();
    graph.nodes[1].name = memgraph::ABSENT.to_owned();
    assert!(matches!(memgraph::stage(&alpha(), &graph, &dir), Err(Error::Absent(_))));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn memgraph_refuses_a_line_break_inside_a_value() {
    let dir = tempfile_dir("memgraph-multiline");
    assert!(matches!(
        memgraph::stage(&alpha(), &typed(), &dir),
        Err(Error::Multiline(_))
    ));
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn ladybug_copy_is_the_native_path_and_its_counts_are_the_documents() {
    let graph = typed();
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 2, alpha())
        .await
        .unwrap();
    provider.load(&graph).await.unwrap();
    let expected = Counts::of(&alpha(), &graph).unwrap();
    assert_eq!(provider.counts(&expected).await.unwrap(), expected);
    assert_eq!(
        provider.read().await.unwrap(),
        egraph_cypher::flat::canon(&graph).unwrap()
    );
}

#[tokio::test]
async fn a_scope_that_holds_less_counts_less() {
    let graph = typed();
    let provider = Provider::open(Engine::Ladybug, Dialect::Cypher, 2, alpha())
        .await
        .unwrap();
    provider.load(&graph).await.unwrap();
    let expected = Counts::of(&alpha(), &graph).unwrap();
    let other = provider.scoped("beta".parse().unwrap());
    let seen = other.counts(&expected).await.unwrap();
    assert!(seen.nodes.values().chain(seen.edges.values()).all(|count| *count == 0));
}

/// A Memgraph of the pinned image that sees `dir` at the same path, and a driver on it.
async fn memgraph_seeing(dir: &Path) -> (Container, Provider) {
    let port = (45_793..45_800)
        .find(|port| std::net::TcpListener::bind(("127.0.0.1", *port)).is_ok())
        .unwrap();
    let server = Container::start(&docker::memgraph_server(
        &format!("egraph-bench-import-test-{}", std::process::id()),
        port,
        Some(dir),
    ))
    .unwrap();
    let uri = format!("127.0.0.1:{port}");
    for _ in 0..60 {
        if let Ok(provider) = Provider::open_at(Engine::Memgraph, Some(&uri), Dialect::Cypher, 1, alpha()).await {
            return (server, provider);
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    // ### The last attempt says why it never answered.
    let provider = Provider::open_at(Engine::Memgraph, Some(&uri), Dialect::Cypher, 1, alpha()).await;
    (server, provider.unwrap())
}

#[tokio::test]
#[ignore = "needs docker and the pinned Memgraph image; make drivers-test"]
async fn memgraph_load_csv_reads_back_the_document() {
    let dir = tempfile_dir("memgraph-live").canonicalize().unwrap();
    let (_server, provider) = memgraph_seeing(&dir).await;
    let graph = single_lines();
    provider.import(&graph, &dir).await.unwrap();
    let held = provider.read().await.unwrap();
    let wanted = egraph_cypher::flat::canon(&graph).unwrap();
    assert_eq!(held.nodes, wanted.nodes);
    assert_eq!(held.edges, wanted.edges);
    let expected = Counts::of(&alpha(), &graph).unwrap();
    assert_eq!(provider.counts(&expected).await.unwrap(), expected);
    fs::remove_dir_all(dir).unwrap();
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
    let dir = std::env::temp_dir().join(format!("egraph-native-{}-{name}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).unwrap();
    dir
}
