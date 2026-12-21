//! The `docker` commands of the ingest race: throwaway containers of the pinned images, on ports of the 45xxx family,
//! each removed by its id. Shell text, not Cypher, so it has its own bank.

use std::ops::Range;
use std::path::Path;

use crate::bank::admin;
use crate::bank::server::{memgraph, neo4j};

/// Host ports a throwaway server may take; `docker run` refuses one a client socket holds.
pub const PORTS: Range<u16> = 45793..45800;

/// Where the offline importer finds its files, and the database it creates, inside its container.
const CSV: &str = "/csv";
const DATABASE: &str = "neo4j";

/// The heap and page cache of the bench's own Neo4j (`tests/integration/drivers/up.sh`), so a throwaway server loads like it.
const NEO4J_SERVER: [&str; 4] = [
    "NEO4J_AUTH=neo4j/egraphbench1",
    "NEO4J_server_memory_heap_initial__size=2G",
    "NEO4J_server_memory_heap_max__size=4G",
    "NEO4J_server_memory_pagecache_size=2G",
];

/// The importer's off-heap share, bounded: it would take most of the host's memory otherwise, and the host is shared.
const IMPORT_OFF_HEAP: &str = "--max-off-heap-memory=12G";

fn run(name: &str) -> Vec<String> {
    ["run", "-d", "--name", name].map(str::to_owned).to_vec()
}

fn mount(host: &Path, inside: &str, mode: &str) -> [String; 2] {
    ["-v".to_owned(), format!("{}:{inside}:{mode}", host.display())]
}

/// A Neo4j server on `data`, answering Bolt on `port`; run as `owner` (`uid:gid`) so the host's files stay the host's.
#[must_use]
pub fn neo4j_server(name: &str, port: u16, data: &Path, logs: &Path, owner: &str) -> Vec<String> {
    [
        run(name),
        ["-u", owner, "-p"].map(str::to_owned).to_vec(),
        vec![format!("127.0.0.1:{port}:7687")],
        mount(data, "/data", "rw").to_vec(),
        mount(logs, "/logs", "rw").to_vec(),
        NEO4J_SERVER
            .iter()
            .flat_map(|env| ["-e".to_owned(), (*env).to_owned()])
            .collect(),
        vec![neo4j::IMAGE.to_owned()],
    ]
    .concat()
}

/// `neo4j-admin database import full` over the files in `csv`, creating the database in `data`.
#[must_use]
pub fn neo4j_import(name: &str, data: &Path, logs: &Path, csv: &Path, owner: &str) -> Vec<String> {
    let mut command = admin::import(CSV, DATABASE);
    command.insert(command.len() - 1, IMPORT_OFF_HEAP.to_owned());
    [
        run(name),
        ["-u", owner].map(str::to_owned).to_vec(),
        mount(data, "/data", "rw").to_vec(),
        mount(logs, "/logs", "rw").to_vec(),
        mount(csv, CSV, "ro").to_vec(),
        vec![neo4j::IMAGE.to_owned()],
        command,
    ]
    .concat()
}

/// A Memgraph server answering Bolt on `port`; `files`, when given, is visible to it read-only at the same path, so a
/// `LOAD CSV` names the path the driver wrote.
#[must_use]
pub fn memgraph_server(name: &str, port: u16, files: Option<&Path>) -> Vec<String> {
    [
        run(name),
        vec!["-p".to_owned(), format!("127.0.0.1:{port}:7687")],
        files.map_or_else(Vec::new, |dir| {
            ["-v".to_owned(), format!("{0}:{0}:ro", dir.display())].to_vec()
        }),
        vec![memgraph::IMAGE.to_owned()],
        ["--also-log-to-stderr", "--telemetry-enabled=false"]
            .map(str::to_owned)
            .to_vec(),
    ]
    .concat()
}
