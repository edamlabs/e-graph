# sparql changelog

This crate's own record; the repo-root `CHANGELOG.md` is the core's. Targets and compatibility: `compat.toml`.
Tags: `sparql-vX.Y.Z`.

## 0.1.0

- A `graph/0.1` document as RDF (the `egraph:` vocabulary) in Oxigraph 0.5.14 (embedded), QLever (image, source
  revision `865503d`) and Apache Jena Fuseki 6.3.0, read back exactly; flat or typed, typed ingests scoped to one named
  graph each.
- Standards: SPARQL 1.1 Query and Update, Graph Store HTTP Protocol, RDF 1.1 N-Triples and N-Quads; RDF-star unused.
- No algorithm: the driver ingests and retrieves. The client-driven BFS (SPARQL has no graph algorithms), the property-path reach check and `sparql-arm` (`bench/1`) belong to `tests/bench/arms`. `ontology`, an OWL/RDFS ontology as a `graph/0.1` and its `view/0.1`, stays.
- `compat.toml` and its gate (`tests/compat.rs`): image names, client and engine crate versions, contract and live tests
  held equal to the code.
- Own version, apart from the core's.
- The engines' own bulk paths (`sparql-import`, of `tests/bench/arms`): Oxigraph's bulk loader over N-Quads, Fuseki `tdb.tdbloader`
  (TDB1, offline, refuses a non-empty directory); QLever's index build is its only path.
- Retrieval over a typed, scoped ingest (`retrieve::retrieve`): lookup, neighbours, a labelled pattern with a name filter, a shortest path (property-path reachability, then a client breadth-first search) and a subgraph of up to 3 hops, held equal to the in-process oracle on the fixture and SNB SF0.1 on Oxigraph, Fuseki and QLever; `sparql-retrieve` (of `tests/bench/arms`).
- The RDF form streams: `rdf::triples` makes the triples of one resource at a time and every store takes them as an iterator (`Triples`): Oxigraph's bulk loader in batches, QLever's N-Quads file and Fuseki's `PUT` (chunked) as they are made, no `Vec<Triple>` of the graph. Peak client memory is in the ingest result (`client`). `Triplestore::load` and `replace` take `Triples`.
- `provider::Provider` (a store and its mapping) meets `port::driver::Driver`; `Triplestore` is `Send + Sync`. `src/` grouped by role: `engine/` (now with `resource`), `ingest/` (`rdf`, `counts`), `retrieve/` (now with `decode`: `decode`, `linked`, `node_of`, `edge_of`); paths changed accordingly.
