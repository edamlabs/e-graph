# Drivers: a graph document in a graph database

A **driver** takes a `graph/0.1` document to an engine outside (or inside) the process, reads it back and retrieves from
it. It runs no algorithm: what each engine computes natively is measured by the bench crate `arms`
(`tests/bench/arms`, see "Algorithms" below). The crate is `cypher` (`crates/drivers/cypher`),
layer `drivers`: it depends on `kernel` and `port`, and the engine clients are reachable only through it
(`[bans]` in `deny.toml`). The identifier rule and the scope live in `port` (`crates/drivers/port`), not in the core: a driver is an
external element, and having none must change nothing the core does; `[bans]` lets only the drivers link it. One provider per engine, each with its **statement bank** (`src/bank/<engine>.rs`, a typed enum:
schema, load, read back, retrieval): no Cypher text lives in logic.

| Engine | Run by |
| --- | --- |
| Neo4j Community (+ GDS Community, for the arms) | container `egraph-bench-neo4j`, port 45790 |
| Memgraph (+ MAGE, for the arms) | container `egraph-bench-memgraph`, port 45792 |
| Ladybug (Kùzu's successor) | in process |

A startup probe reads the server version and refuses one that is not the pinned prefix (`Error::Version`).

## Versions and compatibility

The driver is external to the core and versions apart from it: a dialect standard or an engine moves on its own, and
having no driver changes nothing the core does. `cypher` and `port` each carry their own `version` in
their `Cargo.toml` and their own `CHANGELOG.md` (the repo-root changelog is the core's).

`crates/drivers/cypher/compat.toml` is the single source of what this driver targets, and no table here repeats it:

- `[contract]`: the core document consumed (`graph/0.1`).
- `[[standard]]`: each dialect with its exact version and the subset exercised (openCypher 9, Neo4j Cypher 5 and 25,
  GQL ISO/IEC 39075:2024, Bolt 4.0/4.1).
- `[[engine]]`: name, pinned image or crate, the server prefix the probe accepts, the tested versions (only what was
  tested: today exactly the pin), `status` (`tested`, `pinned` or `known-broken`), the date verified, the client crate
  and its version.
- `[[deviation]]`: what an engine does differently, measured (the list under "Differences measured" below).

`port` has no engine: its `compat.toml` holds only its version, `release_tag` and the contract.
`cargo test -p integration drivers::cypher::compat` (no Docker) holds the manifest equal to the code: the image and server prefix
to the bank (`bank::server`), the client versions to `Cargo.lock`, the images to `tests/integration/drivers/up.sh`, the contract to
`graph::SCHEMA`, and each `tested` engine to a test named `<engine>_...`. Moving an engine means editing the bank, the
manifest, the changelog and the driver version together; the gate refuses a partial move.

**Release tags**: `cypher-vX.Y.Z`, `port-vX.Y.Z` (and `sparql-vX.Y.Z`, see `15-SPARQL.md`), one
per crate, semver on the driver's own surface and compatibility: a new engine or dialect version is a minor, a dropped
one or a changed contract a major. The core's tags are its own and never move a driver's.

## Scope

e-graph parses a domain (code, an ontology) into a graph and **imports** it into a database; the SDK drives that
ingest. What a system then does on the database is its own business: e-graph is not an SDK over Neo4j or FalkorDB. A
driver therefore owns two things: **ingest** — the load, bulk and exact, measured against the engine's native importer —
and a **basic retrieval** in its dialect (point lookup, neighbours, a filtered pattern, a path, a subgraph), there for
testing and verifying what was imported, not to rival the engine's own clients. The native algorithms are the bench's,
not the driver's: they live in `tests/bench/arms`.

## Typed and flat

`Mode` (`port`) is `Typed` (the default) or `Flat`. **Typed** is what a system downstream wants: the store
holds `(:Module)-[:IMPORTS]->(:Module)`, a label per node label, a type per edge label, and `id` is unique per label
(constraint on Neo4j, index on Memgraph, primary key of the node table on Ladybug). **Flat** is the mapping below, one
label and one type for all, which the bench measures: the arms set it explicitly (`--mode flat` is their default), so
`make bench` numbers do not move. Neither mode relabels: the graph's labels are written as they come, renamed only to
fit the dialect, and relabelling is the core's job upstream (`relabel/0.1`).

**The identifier rule** (`port`, the same for every driver):

- A node label is `PascalCase`, an edge label `UPPER_SNAKE`. A label is cut into words at every character that is not
  an ASCII letter or digit and at every lower-to-upper step (`HTTPServer` is `HTTP`, `Server`); `my-label`, `my_label`
  and `my label` are the same two words.
- What survives is `[A-Za-z0-9_]` starting with a letter, so no Cypher, GQL or IRI local name needs escaping. Cypher
  still writes every label and type in backticks, because a label may equal a keyword. A label with no such name
  (empty, `ü`, `1st`) is refused: `NamingError::Unnameable`.
- **Injective or refused.** Two labels of one kind with one name (`my-label` and `my_label`, both `MyLabel`) fail before
  anything is written: `NamingError::Collision` names the name and the labels. Where one namespace holds nodes and
  edges (an IRI base) a node and an edge with one name fail too: `NamingError::Overlap`.
- An optional prefix goes before each name in its case (`code`: `CodeModule`, `CODE_IMPORTS`); in SPARQL the namespace is
  the IRI base instead (`Mapping::base`, default `https://github.com/edamlabs/e-graph/ns/type/`).
- The document's own label stays as the `label` property of every node and edge, so `read` returns the graph unchanged
  in both modes (`ingest::flat::canon` is the comparison).

A label or a type cannot be a Cypher parameter, so a typed load groups the rows (`mapping::Mapping::plan`): one batched
statement per node label and per (type, from-label, to-label), from a template of `bank::typed` whose slots are filled
only with the names the mapping made. Neo4j and Memgraph run those statements; Ladybug creates a node table per label
and one `REL TABLE GROUP` per type (a table per pair of end labels, all answering to `-[:IMPORTS]->`) and `COPY`s each
from its own CSV. The bench's algorithms keep working on it (`arms`, typed mode): GDS projects the `EGraph` nodes and `'*'` types with
the weights, MAGE runs on the store as is (both see every scope the store holds: the bench loads one graph into an
empty store), the BFS and SSSP sources are matched by scope and `id`.

### Scope: an ingest owns what it wrote

The importer writes into a database that is someone else's. A typed ingest therefore never clears the database: it
replaces what **its own scope** wrote, and nothing else. `Mapping::scope` (`port::scope::Scope`: a non-empty word of
ASCII letters, digits, `_` and `-`, not starting with `-`) is **required** for typed mode; without it the load fails
with `Error::NoScope`. There is no default, deliberately: a default scope, or one derived from the graph's `domain` or
`title` (both optional and not unique), would make two imports that never met replace each other silently, which is
the destructive behaviour this removes. Flat mode has no scope: it owns `:Node` and `:EDGE`, as it always did.

- **Neo4j, Memgraph**: every typed node carries a marker label `EGraph` (`bank::typed::MARKER`) beside its own and the
  property `scope`. A composite uniqueness constraint on `(EGraph.scope, EGraph.id)` (Neo4j Community and Memgraph
  both take it) holds the id unique inside its scope only: the same id in two scopes, or in the user's own `:Module`,
  does not clash. Replace is: edges between the scope's nodes first, in batches of 50 000 (Neo4j: `CALL { } IN
  TRANSACTIONS`, as the flat clear since wiki-Talk; Memgraph: one statement), then `DETACH DELETE` of the scope's
  nodes, then the load. Read-back, `linked` and the traversal sources match `(:EGraph {scope: $scope})`. The user's
  nodes and the edges among them are never matched.
- **Ladybug**: tables are per label and fixed, so a table is shared by every scope that uses the label. It is created
  only when missing, carries `key` (the primary key, `scope:id`, which is why a scope holds no `:`), `scope` and `id`;
  a relationship group grows by the pairs it lacks (`ALTER TABLE ... ADD FROM .. TO ..`); the delete is
  `WHERE n.scope = $scope` over the untyped match, which skips tables with no `scope` column. A node table named
  `EGraph` lists the scopes (a row each) and guarantees the `scope` property exists to be matched; a document label
  that names `EGraph` is refused (`Error::Reserved`). Limits: a table of the user's with the same label as one of ours
  but another shape is refused by `COPY`, never altered; tables are never dropped, so an emptied scope leaves empty
  tables behind.
- `Provider::scoped(scope)` gives the same store (same Ladybug database) under another scope. `Provider::query(text)`, a
  statement of the user's own (how a test stands where the user stands: seeding and checking their data, wiping a
  server), is **not** public API: it exists only under the `raw` feature, which the crate's own tests turn on
  (a dev-dependency on itself) and nothing else does. No path from request text to a statement remains: retrieval is
  typed.

`Provider::linked(from_label, edge_label, to_label)` shows what a typed ingest wrote: the id pairs the type joins
between two labels, in the document's words.

## Retrieval

`Provider::retrieve(&Retrieve) -> Answer` (`port::retrieve`, the vocabulary every driver shares) answers five
questions over a typed, scoped ingest, and nothing else is asked of an engine here. A request names labels and types as the
document does; the mapping turns them into `Ident`s (a label with no name is `Error::Naming`, flat is `Error::Flat`, no
scope `Error::NoScope`), so no request text reaches a statement; the one value that is data, a name, is a parameter.

| Request | Asks | Answer |
| --- | --- | --- |
| `Lookup { id }` | the node, with its label and every property | `Node(Option<Node>)` |
| `Neighbours { id, direction, kind }` | the ids one edge away, `Out`, `In` or `Both`, over edges of `kind` when given | `Ids` |
| `Pattern { from, kind, to, name }` | the id pairs `kind` joins from a `from` node to a `to` node, the `to` node named `name` when given | `Pairs` |
| `Path { from, to }` | a shortest path by hops following edge direction; a node is at distance 0 from itself | `Path(Option<Path>)`, `length()` |
| `Subgraph { id, hops, direction }` | the nodes within `hops` (1 to 3, `Hops`) and every edge among them, as a `graph/0.1` subset | `Subgraph(Graph)`, nodes by id, edges by ends |

An id or a label the store lacks asks for nothing (no node, no neighbours, an empty pattern, no path, an empty subgraph);
it is not an error. Everything is read inside the scope: the marker label and `scope` on the servers, the scope's keys
and column on Ladybug. The answers are held equal, in the tests and on LDBC SNB SF0.1, to `port::retrieve::Reference`,
the same questions answered from the graph in process (any shortest path counts; a path is checked as a walk of the
right ends and length).

| Engine | lookup, neighbours, pattern | path | subgraph |
| --- | --- | --- | --- |
| Neo4j | one statement each | native: `shortestPath((a)-[*]->(b))`; GQL (`CYPHER 25`): `ANY SHORTEST (a)-[]->+(b)`; both filtered to the scope | client: one hop statement per level |
| Memgraph | one statement each | native: `-[*BFS (r, n \| n.scope = $scope)]->`, `LIMIT 1` | client |
| Ladybug | one statement each, by primary key (`scope:id`) | native: `-[* SHORTEST 1..N]->`, N the scope's node count | client |

A subgraph is client-driven on every engine: a variable-length pattern enumerates trails, exponential on a hub, so each
hop is one statement over the frontier (`UNWIND $ids AS i MATCH (a:EGraph {scope: $scope, id: i})`: an index seek per id; the first form, `WHERE a.id IN $ids` after the pattern, made Memgraph scan the label, 235 ms per neighbours request on SNB SF0.1), then one for the nodes and one for the edges among them.
The GQL dialect differs from Cypher in the path statement only; the rest is the same text in both. The statements are
members of the banks (`TypedStatement`, `Neo4jStatement::PathTyped`, `MemgraphStatement::PathTyped`,
`LadybugStatement::*Scoped`), composed once in `retrieve.rs` over what each engine reads.

`cypher-retrieve --engine ... --dataset <dir> [--dialect cypher|gql] [--seed N] [--count N] --out <dir>` ingests a
dataset typed and scoped, answers `count` seeded requests of each kind, checks each against the oracle and writes the
count equal and the p50 and p99 latency of one client: a smoke, not a benchmark.

## The mapping (flat)

One model for the three engines, so one fixture, one test and one arm serve them all:

- **Nodes**: label `Node`; properties `id`, `label`, `name`, `parent`, `metrics`, `props`, `source`, `traits`.
- **Edges**: relationship type `EDGE`; properties `label`, `weight`, `props`.
- **Containment is the `parent` property, not a `CONTAINS` edge.** An edge would be indistinguishable from a user edge
  and every algorithm would walk it. The forest stays readable (`MATCH (n:Node {parent: $id})`) and no projection sees it.
- **Maps are JSON text.** `metrics`, `props`, `source` and `traits` travel as one JSON string each (`NodeRow` in
  `ingest/flat.rs`), because Neo4j and Ladybug cannot hold a map as a property and Ladybug's schema is fixed first. A missing
  `props` or `source` is an absent property and reads back as absent. Round trip is exact for every value JSON writes
  (the fixture holds a name with quotes and one with a line break, and an empty name).
- **The document's label and the edge's label are properties** (`n.label`, `e.label`), not engine labels or types:
  Ladybug needs one table per label and dynamic DDL, and the algorithms project one type. The cost: the engine's label
  index is not used to select a role; an index on `Node(id)` is (unique constraint on Neo4j, index on Memgraph, primary
  key on Ladybug).
- **Not loaded**: `signals`, `intrinsics`, `namespaces`, `annotations` (the engines hold the graph, not what is said
  about it). `read` returns a document with those empty; `ingest::flat::canon` gives the original in the same order for comparing.

## Load: the engine's path

| Engine | Path | Measured, 100k vertices / 600k edges, 4 threads |
| --- | --- | --- |
| Neo4j | `UNWIND $rows` in batches of 10 000: nodes, then edges matched through the unique constraint | 23-35 s |
| Memgraph | the same, matched through the index | 15-25 s |
| Ladybug | two CSV files and `COPY Node FROM`, `COPY EDGE FROM` | 1.6 s |

The Bolt path is the portable one, not the fastest an engine has. The native paths are built, as an explicit
`Load::Native` beside `Load::Bolt` (`cypher-import --engine neo4j|memgraph|ladybug --load bolt|native`), and
they write the same typed, scoped result, checked by counts per label and per type against the dataset's (and by a
full read-back on small graphs). Measured on LDBC SNB SF1 (3.18M nodes, 17.3M edges, typed), median of 3 native runs
and one Bolt run, on a shared machine (load 5-16); every figure and the other datasets are in the ingest report.

| Engine | Bolt | Native | What the native path is, and what it cannot do |
| --- | --- | --- | --- |
| Neo4j Community | 406 s | 38 s | `neo4j-admin database import full` in a throwaway container: **offline**, builds a new database, so it cannot honour a scope in a store that holds others: `Error::Offline`, the driver takes an empty target only. The scope constraint is created once the server starts. Backslash is not an escape; an empty field is no property, `""` the empty string |
| Memgraph | 341 s | 99 s | `LOAD CSV` in `IN_MEMORY_ANALYTICAL` storage mode, transactional mode restored before the constraint. **Online**, scoped (rows carry the scope). It reads text, so the weight goes through `toFloat`, and it drops a line break inside a quoted value: the writer refuses such a name (`Error::Multiline`) instead of loading it altered. Files are read from the server's filesystem (bind mount) |
| Ladybug | 64 s | 64 s | `COPY FROM` was already the path; one node table per label, one REL TABLE GROUP per type |

Neo4j Community has no online bulk path, and `neo4j-admin` needs the database stopped: a native Neo4j load is a fresh
store, never an addition to one. The Bolt path materialises every parameter row in the client (the arm held about 15 GB
at SF1): that is today's driver, measured as it is.

## Algorithms: the bench's, not the driver's

The drivers ingest and retrieve; they hold no algorithm. Every native algorithm runs from `tests/bench/arms`, which
depends on `cypher` (feature `raw`: `Provider::rows`, a statement of the caller's own and its typed rows) and holds the
statements. The tree is the map of the mathematical engine behind each system the bench measures:
`tests/bench/arms/src/algo/<category>/<engine>.rs`, a typed statement bank per engine and category (traversal, paths,
components, layers, centrality, community, clustering) and, in its header, the definition the engine really computes.
The table below is the index of that tree for the Cypher family.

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
gives it: the recursive-relationship traversals. `var_length_extend_max_depth` defaults to 30; the arm raises it to
the node count before a traversal (the retrieval path does the same on its connection).

### Differences measured, not guessed

- **`neo4rs` 0.8.1 talks to Neo4j 2026.11** although it offers Bolt 4.0 and 4.1 only; no older Neo4j LTS was needed.
  Against Memgraph it must name the database (`memgraph`): its default, `neo4j`, is refused.
- **Procedures stream lazily**: over `RUN` without a pull, `CALL gds.graph.drop(...)` never ran and the projection stayed.
  Statements with procedure side effects are pulled to the end.
- **GDS Community caps every algorithm at 4 cores**; the arm clamps `concurrency` to 4.
- **PageRank is not normalised in GDS** (the six-vertex fixture sums to about 5) and sums to 1 in Memgraph:
  compare ranks, not values, across engines. Memgraph's Louvain labels an isolated vertex `-1`.
- **A traversal's source**: Memgraph's `*BFS`/`*WSHORTEST` and Ladybug's recursive match leave the source out; the
  arm adds it at 0. GDS's Dijkstra includes it. BFS and SSSP from the same source agree on the three engines to the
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

The binary is `cypher-arm` of the `arms` crate (`tests/bench/arms/src/bin/cypher-arm.rs`, `cargo build --release -p arms`),
beside `cypher-import` (the ingest race) and `cypher-retrieve` (the retrieval smoke), all built on the drivers; the
core's own arm, `kernel-arm`, is there too.

`cypher-arm --engine neo4j|memgraph|ladybug --dataset <dir> --algorithm <name> --out <dir> [--threads N] [--dialect cypher|gql] [--mode flat|typed] [--scope <name>]`
reads `<dir>/<name>.v`, `.e` and `.properties` (Graphalytics: source vertices, PageRank and CDLP iterations, damping,
directedness), loads, runs, and writes `bench/1`: `result.json` (`load_ms`, `project_ms`, `algorithm_ms`, `rss_kb`,
`output`, `notes`) and `output.tsv`, one `vertex<TAB>value` per line, numeric ids in numeric order. An engine that lacks
the algorithm writes `unsupported: true` and no output. `rss_kb` of an embedded engine is the process's `VmHWM`; of a
server it is the container's cgroup `memory.peak` since it started (the JVM's heap included), or `null` where the cgroup
is not readable; `notes` says which.

## How to run

```
make drivers-up        # downloads the GDS jar once into target/drivers/plugins; containers on 45790, 45791, 45792; ids in target/drivers
make drivers-test      # every ignored test of the crate and of `arms` (engines, typed, ingest) against them, one thread (the servers hold one graph)
make drivers-down      # kills by the kept ids
cargo test -p cypher -p arms    # Ladybug, no server needed
```

Ports 45790-45792 sit in the 45xxx family; the host's ephemeral range overlaps it (`32768-60999`), so a start can find
a port taken by a client socket: `docker run` then fails with `address already in use` and `up.sh` stops.

## Python

`crates/bindings/python` (package `python`, PyO3 0.30, abi3 for CPython ≥ 3.12) builds one extension module and wheel,
`egraph`, with maturin: both drivers, the retrieval oracle and `relabel`, nothing else of the core. The SDK reaches it
through its `drivers` extra (`egraph_sdk.clients.store.StoreClient`); the binding itself needs no SDK.

```python
import egraph

driver = await egraph.cypher("neo4j", "db:7687", scope="code", user="neo4j", password="...")   # or "ladybug", in process
driver = await egraph.sparql("oxigraph", scope="code")                                         # "qlever", "fuseki": the pinned containers
driver = await egraph.endpoint("https://host/ds/sparql", "https://host/ds/data", scope="code") # a user's own SPARQL 1.1 server
await driver.ingest(graph_json)                       # str or bytes, graph/0.1
await driver.neighbours("m1", "in", "imports")        # frozenset[str]
await driver.subgraph("m1", hops=2)                   # graph/0.1 JSON text
oracle = egraph.reference()                           # the same five questions, answered in process from the last ingest
```

- **What crosses.** A contract document (graph in; node and subgraph out; a relabel map) crosses as JSON text, copied
  once and parsed on a tokio worker, off the GIL; ids, pairs and paths cross as Python values. A dict walked by
  `pythonize` costs twice the JSON text at 1k, 10k and 100k nodes (`.ergon/reports/bindings/bench.md`).
- **Async.** Every store call returns an awaitable (`pyo3-async-runtimes`, tokio). The synchronous stores — the SPARQL
  driver's `ureq` client and Ladybug — run on tokio's blocking pool: an asyncio ticker kept a 2 ms worst gap during a
  200 ms blocking call, against 201 ms for a sync method. A driver is held behind an `Arc<RwLock>`: an ingest waits for
  the questions in flight, questions run together.
- **Login.** `Provider::open_at` takes an optional `Login`; absent, the test server's (`bank::server`). The server's
  version is still probed and an unpinned one refused. A wrong password is refused only after `neo4rs` 0.8.1's pool
  retries with backoff (about 30 s), which the client does not let a caller shorten.
- **Errors.** A store's refusal is `egraph.DriverError` in the store's words; a word outside its set, a scope outside
  the naming rule, a reach outside 1-3, a document outside its contract are `ValueError`; a document that is not text,
  `TypeError`.
- **Tests.** `make bindings` builds the module in debug and runs the conformance tests: Ladybug and Oxigraph answer
  every lookup, neighbourhood, label pattern, path and subgraph of the typed fixture as the oracle does. `make bindings
  ARGS='-m live'` adds Neo4j and Memgraph after `make drivers-up`, and a user's endpoint over a Fuseki the test starts.
- **Version.** The wheel carries its own version in `crates/bindings/python/pyproject.toml`, tags `python-vX.Y.Z`;
  a driver release it embeds moves it by the same rule as the driver's own.
- **Wheels.** `.github/workflows/python.yml` builds, on manylinux_2_34 x86_64 (Ladybug needs OpenSSL 3, which 2_28 lacks), an abi3 wheel (CPython ≥ 3.12) and a
  `cp314t` wheel (free-threaded 3.14: abi3 has no free-threaded form, so PyO3 falls back to the version's own ABI; the
  module runs with the GIL off). Each wheel is installed in its interpreter and runs the conformance tests. It runs on
  every PR that touches the binding; it publishes to PyPI (trusted publishing, environment `release`) only on a
  `python-v*` tag. Ladybug links the system OpenSSL, which the repaired wheel carries. `abi3t` (3.15) and other
  platforms are not built yet.

## Licences

`deny.toml` gains `CDLA-Permissive-2.0` (`webpki-roots`, the Mozilla roots `neo4rs` links for TLS): a permissive data
licence, no copyleft. `lbug` is MIT, `neo4rs` MIT. Seven RUSTSEC *unmaintained* advisories reach the tree through
`neo4rs` (`instant`, `paste`, `backoff`, `rustls-pemfile`, `chrono`, `chrono-tz`, `chrono-tz-build`) and are ignored
by id with a reason; none touches `kernel`. The GDS plugin jar is a server-side download, never linked.
