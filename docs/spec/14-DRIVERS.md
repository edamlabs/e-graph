# Drivers: a graph document in a graph database, and the database's own algorithms

A **driver** takes a `graph/0.1` document to an engine outside (or inside) the process, reads it back, and runs the
engine's **native** algorithm on it, returning `vertex → value`. The crate is `egraph-cypher` (`crates/drivers/cypher`),
layer `drivers`: it depends on `egraph-core` only, and the engine clients are reachable only through it
(`[bans]` in `deny.toml`). One provider per engine, each with its **statement bank** (`src/bank/<engine>.rs`, a typed enum:
schema, load, read back, projection, algorithm calls): no Cypher text lives in logic.

| Engine | Pinned | Client | Algorithms | Run by |
| --- | --- | --- | --- | --- |
| Neo4j Community + GDS Community | `neo4j:2026.11.0-community`, GDS 2026.11.0 | `neo4rs` 0.8.1 (Bolt) | every one of the contract | container `egraph-bench-neo4j`, port 45790 |
| Memgraph + MAGE | `memgraph/memgraph-mage:3.15.0` | `neo4rs` 0.8.1 (Bolt) | bfs, scc, wcc, pagerank, louvain, sssp, lcc | container `egraph-bench-memgraph`, port 45792 |
| Ladybug (Kùzu's successor) | crate `lbug` 0.23.1 | embedded | bfs, sssp | in process |

A startup probe reads the server version and refuses one that is not the pinned prefix (`Error::Version`).

## Scope

e-graph parses a domain (code, an ontology) into a graph and **imports** it into a database; the SDK drives that
ingest. What a system then does on the database is its own business: e-graph is not an SDK over Neo4j or FalkorDB. A
driver therefore owns two things: **ingest** — the load, bulk and exact, measured against the engine's native importer —
and a **basic retrieval** in its dialect (point lookup, neighbours, a filtered pattern, a path, a subgraph), there for
testing and verifying what was imported, not to rival the engine's own clients. The native algorithms serve the bench.

## The mapping

One model for the three engines, so one fixture, one test and one arm serve them all:

- **Nodes**: label `Node`; properties `id`, `label`, `name`, `parent`, `metrics`, `props`, `source`, `traits`.
- **Edges**: relationship type `EDGE`; properties `label`, `weight`, `props`.
- **Containment is the `parent` property, not a `CONTAINS` edge.** An edge would be indistinguishable from a user edge
  and every algorithm would walk it. The forest stays readable (`MATCH (n:Node {parent: $id})`) and no projection sees it.
- **Maps are JSON text.** `metrics`, `props`, `source` and `traits` travel as one JSON string each (`NodeRow` in
  `flat.rs`), because Neo4j and Ladybug cannot hold a map as a property and Ladybug's schema is fixed first. A missing
  `props` or `source` is an absent property and reads back as absent. Round trip is exact for every value JSON writes
  (the fixture holds a name with quotes and one with a line break, and an empty name).
- **The document's label and the edge's label are properties** (`n.label`, `e.label`), not engine labels or types:
  Ladybug needs one table per label and dynamic DDL, and the algorithms project one type. The cost: the engine's label
  index is not used to select a role; an index on `Node(id)` is (unique constraint on Neo4j, index on Memgraph, primary
  key on Ladybug).
- **Not loaded**: `signals`, `intrinsics`, `namespaces`, `annotations` (the engines hold the graph, not what is said
  about it). `read` returns a document with those empty; `flat::canon` gives the original in the same order for comparing.

## Load: the engine's path

| Engine | Path | Measured, 100k vertices / 600k edges, 4 threads |
| --- | --- | --- |
| Neo4j | `UNWIND $rows` in batches of 10 000: nodes, then edges matched through the unique constraint | 23-35 s |
| Memgraph | the same, matched through the index | 15-25 s |
| Ladybug | two CSV files and `COPY Node FROM`, `COPY EDGE FROM` | 1.6 s |

The Bolt path is the portable one, not the fastest Neo4j has: `neo4j-admin database import` or `LOAD CSV` from a mounted
directory would beat it, and Memgraph's `LOAD CSV` reads every value as a string. Neither is built; the bench harness
reports load time apart so the gap is visible, not hidden.

## Algorithms

`vertex → value` from the engine's own call; where an engine needs the graph in memory first, the projection is timed
apart (`project_ms`).

| Algorithm | Neo4j (GDS) | Memgraph (MAGE) | Ladybug |
| --- | --- | --- | --- |
| bfs (depth) | `gds.allShortestPaths.dijkstra.stream`, unweighted: `gds.bfs.stream` returns the visit order, not depths | `(s)-[*BFS]->(t)`, `size(path)` | `-[* SHORTEST 1..N]->`, `length` |
| sssp | the same, `relationshipWeightProperty: 'weight'` | `*WSHORTEST (r, n \| r.weight)` | `* WSHORTEST(weight)`, `cost` |
| wcc | `gds.wcc.stream` | `weakly_connected_components.get` | no |
| scc | `gds.scc.stream` | `nxalg.strongly_connected_components` (NetworkX in Python: 9 s on 100k/600k) | no |
| pagerank | `gds.pageRank.stream`, tolerance 0 | `pagerank.get` | no |
| cdlp | `gds.labelPropagation.stream` | none | no |
| louvain | `gds.louvain.stream` (undirected projection) | `community_detection.get` | no |
| layers | `gds.dag.longestPath.stream`, longest path from a source = layer (a DAG only) | none (`graph_util.topological_sort` gives an order, not layers) | no |
| lcc | `gds.localClusteringCoefficient.stream` (undirected projection) | `nxalg.clustering` | no |

What an engine lacks is `unsupported`, not emulated: the arm writes `{"unsupported": true}` and no output.

**Ladybug's `algo` extension (K-Core, Louvain, PageRank, SCC, WCC) cannot be used from the crate.** `INSTALL algo` works
(it downloads `libalgo.lbug_extension`), `LOAD algo` fails: first `libnetworkit.so` and `libarrow.so.2600` are not found;
supplying both from the `networkit` and `pyarrow==26.0.0` wheels, it fails again with
`undefined symbol: _ZTIN4lbug8function17TableFuncBindDataE`: the extension expects the host to export Ladybug's symbols and
the statically linked crate does not. Stopped there (two failures of the same kind). Ladybug runs what Cypher itself
gives it: the recursive-relationship traversals. `var_length_extend_max_depth` defaults to 30; the driver raises it to
the node count before a traversal.

### Differences measured, not guessed

- **`neo4rs` 0.8.1 talks to Neo4j 2026.11** although it offers Bolt 4.0 and 4.1 only; no older Neo4j LTS was needed.
  Against Memgraph it must name the database (`memgraph`): its default, `neo4j`, is refused.
- **Procedures stream lazily**: over `RUN` without a pull, `CALL gds.graph.drop(...)` never ran and the projection stayed.
  Statements with procedure side effects are pulled to the end.
- **GDS Community caps every algorithm at 4 cores**; the driver clamps `concurrency` to 4.
- **PageRank is not normalised in GDS** (the six-vertex fixture sums to about 5) and sums to 1 in Memgraph:
  compare ranks, not values, across engines. Memgraph's Louvain labels an isolated vertex `-1`.
- **A traversal's source**: Memgraph's `*BFS`/`*WSHORTEST` and Ladybug's recursive match leave the source out; the
  driver adds it at 0. GDS's Dijkstra includes it. BFS and SSSP from the same source agree on the three engines to the
  last digit on the 100k/600k dataset.
- **Undirected datasets**: GDS projects `UNDIRECTED`; Memgraph and Ladybug have no such mode, so the arm loads both
  directions (`Dataset::mirrored`).
- **GQL on Neo4j 2026.11** (flag `--dialect gql`, `Dialect::Gql`): Neo4j runs it as `CYPHER 25` plus the GQL clauses. Measured:
  - `UNWIND $rows AS r` becomes `FOR r IN $rows`, and `FOR` is refused under `CYPHER 5` (the database default here) and
    accepted under `CYPHER 25`: the driver prefixes every GQL statement with `CYPHER 25 `.
  - `CREATE` becomes `INSERT`; both are accepted under `CYPHER 5` and `CYPHER 25`.
  - `(n IS Node)` is accepted beside `(n:Node)`; the bank keeps the colon form, valid in both.
  - **Not reproduced**: `sum()` of an empty set is `0`, not `null`, in `CYPHER 5` and `CYPHER 25` alike on this server;
    `TRIM` and `trim(BOTH ' ' FROM x)` agree; undirected `-[e]-` matches are accepted.
  - The round trip and the SCC/WCC fixture pass under `Dialect::Gql` (GDS procedures included, under `CYPHER 25`).
  Memgraph and Ladybug speak no GQL: the flag does not touch them.

## The arm

`egraph-cypher-arm --engine neo4j|memgraph|ladybug --dataset <dir> --algorithm <name> --out <dir> [--threads N] [--dialect cypher|gql]`
reads `<dir>/<name>.v`, `.e` and `.properties` (Graphalytics: source vertices, PageRank and CDLP iterations, damping,
directedness), loads, runs, and writes `bench/1`: `result.json` (`load_ms`, `project_ms`, `algorithm_ms`, `rss_kb`,
`output`, `notes`) and `output.tsv`, one `vertex<TAB>value` per line, numeric ids in numeric order. An engine that lacks
the algorithm writes `unsupported: true` and no output. `rss_kb` of an embedded engine is the process's `VmHWM`; of a
server it is the container's cgroup `memory.peak` since it started (the JVM's heap included), or `null` where the cgroup
is not readable; `notes` says which.

## How to run

```
make drivers-up        # downloads the GDS jar once into target/drivers/plugins; containers on 45790, 45791, 45792; ids in target/drivers
make drivers-test      # the ignored tests against them, one thread (the servers hold one graph)
make drivers-down      # kills by the kept ids
cargo test -p egraph-cypher    # Ladybug, no server needed
```

Ports 45790-45792 sit in the 45xxx family; the host's ephemeral range overlaps it (`32768-60999`), so a start can find
a port taken by a client socket: `docker run` then fails with `address already in use` and `up.sh` stops.

## Licences

`deny.toml` gains `CDLA-Permissive-2.0` (`webpki-roots`, the Mozilla roots `neo4rs` links for TLS): a permissive data
licence, no copyleft. `lbug` is MIT, `neo4rs` MIT. Seven RUSTSEC *unmaintained* advisories reach the tree through
`neo4rs` (`instant`, `paste`, `backoff`, `rustls-pemfile`, `chrono`, `chrono-tz`, `chrono-tz-build`) and are ignored
by id with a reason; none touches `egraph-core`. The GDS plugin jar is a server-side download, never linked.
