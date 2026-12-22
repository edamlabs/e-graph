# The SPARQL driver

`crates/drivers/sparql` (`sparql`, depends on `kernel` and `port`) carries a `graph/0.1` document to a triple
store as RDF, reads it back unchanged, asks the store a question SPARQL can answer, and turns an RDF ontology into a
graph. It runs no algorithm: the one a bench measures on these stores (BFS, client-driven) is in `tests/bench/arms`,
which is also home to the arm, the ingest race and the retrieval smoke (below). It is the SPARQL family of the query plan (`TODO_query`, step 6). Layer: a driver — it talks to something outside
the process (two of the three engines run in containers).

## Engines

| Engine | How it runs | Bulk path |
| --- | --- | --- |
| Oxigraph | embedded, in memory (`default-features = false`: no RocksDB) | `BulkLoader` + `commit()` |
| QLever | Docker `adfreiburg/qlever`, `qlever-index` then `qlever-server` | N-Triples file, index build, server start |
| Apache Jena Fuseki | Docker `secoresearch/fuseki` (**TDB1** + text index) | Graph Store `PUT` of N-Triples into a named graph |
| A user's own endpoint | any SPARQL 1.1 server the user runs, reached by URL (`Provider::remote`) | Graph Store `PUT` of N-Triples into the scope's named graph |

The image serves TDB1 (`tdb:DatasetTDB` in its assembler), not TDB2 as this document said before: a database built with
`tdb2.tdbloader` is refused by the server, so the native loader below is `tdb.tdbloader`.

Versions, standards and measured deviations: `crates/drivers/sparql/compat.toml` (below).

A user's endpoint (`engine::remote`) is two URLs — the query service and the Graph Store service — and an optional login
sent as HTTP basic authentication. Opening asks it `SELECT * WHERE {}` once, so a wrong URL or login fails at open. The
driver starts and removes nothing there: a typed ingest replaces its scope's named graph and no other, and every read
names that graph with `FROM`. Its version reads `remote <query URL>`; its memory is not the driver's to read (0). Its
live conformance runs against a Fuseki the test starts, reached by URL alone.

### Versions and compatibility

The driver versions apart from the core (`sparql`, own `version`, own `CHANGELOG.md`); a standard or an engine
moving never touches the core. `compat.toml` is the single source, with the same sections as the Cypher driver's
(`14-DRIVERS.md`): `[contract]` (`graph/0.1`), `[[standard]]` (SPARQL 1.1 Query, Update, Graph Store HTTP Protocol; RDF
1.1 N-Triples, N-Quads; RDF-star declared unused), `[[engine]]` (image or crate, tested version, status, date, client)
and `[[deviation]]`. Two things it records that the code does not pin: the QLever and Fuseki images are pulled as
`latest`, so the tested build is its source revision (QLever `865503d`) or version (Fuseki 6.3.0) plus the image digest;
Oxigraph is the crate, 0.5.14. `cargo test -p integration drivers::sparql::compat` (no Docker) holds it equal to the bank's image
names, the Makefile's `docker pull`, `Cargo.lock`, `graph::SCHEMA` and the `<engine>_...` live tests. Release tag:
`sparql-vX.Y.Z`.

Containers are named `egraph-bench-qlever` / `egraph-bench-fuseki`, on host ports 45701 / 45703 bound to 127.0.0.1.
The driver starts them and removes them by id when its handle drops; the id is recorded in
`<work>/records/<name>.cid`, which `make sparql-down` reads to remove what a crashed run left. Nothing else is touched.

## The RDF form

Namespace `eg:` = `https://github.com/edamlabs/e-graph/ns/`.

| Triples | Meaning |
| --- | --- |
| `eg:graph a eg:Graph ; eg:schema, eg:domain, eg:title` | the document |
| `eg:node/<id> a eg:Node ; eg:id, eg:seq, eg:label, eg:name` | a node; `<id>` percent-encoded; `eg:seq` keeps the order |
| `... eg:parent eg:node/<p>` | containment |
| `... eg:metrics, eg:props, eg:source` | JSON text, present when the node has them |
| `eg:edge/<i> a eg:Edge ; eg:index, eg:from, eg:to, eg:label, eg:weight [; eg:props]` | an edge, one resource each |
| `eg:node/<from> eg:link eg:node/<to>` | the same edge as a plain triple, so property paths can walk it |

Edge weight and label ride on a resource, not on RDF-star: QLever does not read RDF-star, and a plain resource is what
all three engines accept. The `eg:link` triple repeats each edge (labels are not on it); reading back ignores it.
Signals, intrinsics, namespaces, annotations and node traits have no term: `encode` refuses them
(`Error::Unsupported`) instead of dropping them. Round trip is exact: nodes, edges, order, weights, JSON fields.

Every statement is a member of `bank::Statement`; the only text built at run time is the list of node IRIs a statement
takes in its `{slot}`.

### Typed and flat

`encode(graph, &Mapping)`: **flat** writes the table above and nothing else, the bench's form. **Typed** (the default
of `Mapping`) adds, under the IRI base (`Mapping::base`, default `https://github.com/edamlabs/e-graph/ns/type/`):
`eg:node/<id> a <base>Module` from the node's label, and `eg:node/<from> <base>IMPORTS eg:node/<to>` from the edge's
type. The `eg:` triples stay (round trip is exact in both modes, `eg:label` is the document's own, a path keeps walking
`eg:link`), so typed is flat plus the types, at the cost of a second triple per node and per edge. A parallel edge is
one typed triple; the edge resources keep the count. Names follow the rule of `docs/spec/14-DRIVERS.md` (`PascalCase`
classes, `UPPER_SNAKE` predicates, injective or refused), and because one base holds classes and predicates alike a
node label and an edge label with one name are refused too (`NamingError::Overlap`). `retrieve::decode::linked` is the retrieval:
the id pairs a type joins between two labels (`Statement::Linked`).

### Scope: a named graph per ingest

A typed ingest never clears the store. `Mapping::scope` (`port::scope::Scope`) is required for typed mode
(`Error::NoScope` without it; no default, for the reason given in `14-DRIVERS.md`), and the triples go into the named
graph `<base>graph/<scope>`: `ingest::rdf::ingest` replaces that graph and no other, so the default graph, the user's own named
graphs and the other scopes stay. Flat writes the store's default and replaces the whole store, as the bench does.
Reads (`decode`, `linked`, `retrieve`, and the arms' BFS) take the graph name and put `FROM <graph>` in front of `WHERE`
(`{dataset}` in the bank's statements), so every engine answers from that graph alone.

| Engine | Replace of one graph |
| --- | --- |
| Oxigraph | `DROP SILENT GRAPH <g>` (`bank::Update`), then the bulk loader into `g` |
| Fuseki | Graph Store `PUT ?graph=<g>`: replaces that graph alone, the `DROP` and the load in one request |
| QLever | no update exists: one N-Quads file per graph, the index rebuilt from every file (`graph.nt` stays the default graph until it is replaced alone) |

Engine differences measured by the test (a user triple in the default graph and one in another named graph, scopes
A and B, then A again with another graph): Fuseki's unqualified default graph is the union of the named graphs (the
real one is `urn:x-arq:DefaultGraph`); QLever's is the union of every graph. A read under `FROM` is exact on all three.

## Retrieval

`retrieve(store, mapping, &Retrieve) -> Answer` (`src/retrieve.rs`; the request and answer types are
`port::retrieve`, described in `14-DRIVERS.md`) answers the five basic questions over a typed, scoped ingest,
each `SELECT` reading `FROM <graph of the scope>`:

| Request | In SPARQL | Native or client |
| --- | --- | --- |
| lookup | `Statement::NodesOf`: the node's `eg:` properties | native |
| neighbours | `HopOut`, `HopIn`, `HopBoth` along `eg:link`, or along the type's predicate when `kind` is given | native |
| pattern | `Linked`, or `LinkedNamed` with `eg:name "<name>"` | native; the name is a literal escaped by `bank::literal` |
| path | `Reachable` (`<a> eg:link+ <b>` `LIMIT 1`) says whether, then a breadth-first search says how far | reachability native, **distance client-side**: a property path returns the set, never the length |
| subgraph | one `Hop*` per level over the frontier, then `NodesOf` and `EdgesFrom` (the edges out of the set; the client keeps those that stay in it, because a second `VALUES` of the set is joined as a product, 10^8 rows on a 3-hop hub, before it filters) | client-driven |

A label is a class IRI and a type a predicate IRI, both from the mapping; the only text a request adds is a name, as a
string literal. The same answers on Oxigraph, Fuseki and QLever, equal to the in-process oracle, on the fixture and on
LDBC SNB SF0.1 (`sparql-retrieve`, a binary of `tests/bench/arms`; results in the bench report).

## Algorithms: the bench's, not the driver's

The driver ingests and retrieves; it holds no algorithm and `compat.toml` states none (`compat_states_no_algorithm`).
What a bench measures on these stores is `tests/bench/arms` (`cargo build --release -p arms`), which depends on `sparql`
and reaches a store through the port the driver already offers (`Triplestore::select`, with `bank::bound` binding a
statement's prefix and slots) and `engine::open`; no `raw` feature is needed, a SPARQL statement is text.

The map of the mathematical engine is the arms' tree: `tests/bench/arms/src/algo/traversal/sparql.rs` is the statement
bank (`Step`, `StepUndirected`, `Reach`) and, in its header, the definition really computed. SPARQL 1.1 has no graph
algorithms, and a property path (`eg:link+`, `eg:link*`) returns the set a path reaches, never the length of the
shortest one. So `bfs` is level-synchronous and client-driven: one `SELECT` per level over the frontier (`Step`, or
`StepUndirected` when `graph.<name>.directed = false`); the engine is the neighbour oracle. `Reach` is the
property-path form (`<source> eg:link* ?o`); the tests check that it names exactly the vertices BFS gives a depth.
Every other algorithm of `bench/1` has no SPARQL form: the arm writes `unsupported`. The runner is
`tests/bench/arms/src/sparql.rs`; the reader of the Graphalytics layout is the shared `arms::graphalytics`.

## The arm

```
sparql-arm --engine oxigraph|qlever|fuseki --dataset <dir> --algorithm <name> --out <dir> [--threads N] [--work <dir>] [--mode flat|typed] [--scope <name>]
```

A binary of the `arms` crate. Writes `result.json` (`bench/1`, the writer shared with every arm) and `output.tsv`
(`vertex<TAB>depth`, sorted by numeric vertex id; a vertex the search never reaches is `9223372036854775807`,
Graphalytics' value). `project_ms` is graph to RDF triples; `load_ms` is the engine's bulk path (QLever: file write,
index build and server start); `algorithm_ms` is the level loop. `rss_kb` is the engine's: this process' peak for
Oxigraph (which includes the arm's own copy of the graph), the container's `docker stats` for the other two (JVM heap
for Fuseki; QLever maps its index, so its figure undercounts). Container start-up is outside every timer.

## Ingest: the engine's own path

`sparql-import` (a binary of `tests/bench/arms`; the race is `arms::sparql::ingest`, its steps, memory and result the
Cypher race's) `--engine oxigraph|fuseki|qlever --load current|native|insert --dataset <dir|graph.json> [--runs 3] [--work d] [--out d] [--full]`
runs the typed ingest of one dataset (a Graphalytics directory with `.vlabel`/`.etype`/`.ids` sidecars, or a
`graph.json`) and writes `<out>/<engine>-<load>-<dataset>.json` (`ingest/1`): per run the steps (`encode`, `serialize`,
`load`, `import`, `start`), total time, peak memory, the load average, and the verification. Verification is the count of
nodes per class and edges per predicate (`ingest::counts::Counts`; a parallel edge is one typed triple, so predicates count
distinct pairs) against the dataset's; `--full` also reads the document back and compares it (small graphs).

| Engine | `current` | `native` | Scope | Online |
| --- | --- | --- | --- | --- |
| Oxigraph | bulk loader from the triples in memory | N-Quads file, `BulkLoader::load_from_reader` | the graph is dropped, then loaded | in-process (in-memory store only) |
| Fuseki | Graph Store `PUT` | `tdb.tdbloader --loc` in a throwaway container, then the server opens the database | **none**: builds a database, refuses a non-empty directory (`Error::Unsupported`) | offline |
| QLever | index build over N-Quads | the same: it is its only path | one file per graph, index rebuilt | offline |

`insert` (Oxigraph) is `Store::extend`, the transactional path, kept for the comparison. The RDF form carries no node
traits, signals or intrinsics, so the import binary strips them first and marks the result `carried_only: true`.
Memory: the `encode` step materialises every triple (`Vec<Triple>`, about 157 million for SNB SF1), so SF1 and Pokec do
not fit; the SPARQL race runs django and SNB SF0.1.

## The ontology converter

`ontology --input <file.owl|ttl|rdf|nt> --out <dir>` writes `graph.json` and `view.json` (`Class` is a
container, strategy `containment`). It is a quick-test converter inside the driver crate, not a domain: it has no
facts/model/rules and no adapter registry. A real ontology domain would be a `crates/domains/<name>` with the
standard layout; the converter's `ontology` module is what it would start from.

- A class is an `owl:Class` IRI or the target of a `rdfs:subClassOf`; id = IRI, name = `rdfs:label` or last segment.
- `owl:deprecated true` classes are skipped.
- `rdfs:subClassOf` is containment. With several named superclasses the **first in the file** is `parent`, the others
  are `subclass` edges from the class to that superclass.
- `C subClassOf [onProperty P ; someValuesFrom D]` is an edge `C -> D` labelled by P's `rdfs:label`.
- Other class expressions (intersections, unions, anonymous fillers) are counted and dropped.

Gene Ontology (`go-basic.owl`, 118 MB RDF/XML, release 2026-07-26): 1 283 913 triples -> 38 092 nodes, 33 407 edges
(19 367 `subclass`, 14 040 restrictions such as `part of`, `regulates`) in 1.7 s; 13 894 obsolete classes skipped,
14 673 classes with several parents; `egraph validate` 0.12 s; `egraph project` core 2.1 s (read 5 ms, parse 29 ms,
write 56 ms), 12 ranks, depth 13. The data is downloaded to `.ergon/scratch/query/`, never committed
(`https://purl.obolibrary.org/obo/go/go-basic.owl`; the brief's `.../obo/go-basic.owl` answers 404).

## Make targets

| Target | Does |
| --- | --- |
| `make sparql-up` | pull the two images |
| `make sparql-down` | remove, by recorded id, any container this driver left |
| `make sparql-test` | every `#[ignore]` server test of the crate and of the arms' `sparql` tests (Fuseki, QLever), one thread, then `sparql-down` |
| `make ontology IN=f OUT=d` | convert an ontology |

Oxigraph and the ontology tests run with `cargo test -p sparql`; the arms' own, with `cargo test -p arms --test sparql`.
