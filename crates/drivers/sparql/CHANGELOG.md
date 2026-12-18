# egraph-sparql changelog

This crate's own record; the repo-root `CHANGELOG.md` is the core's. Targets and compatibility: `compat.toml`.
Tags: `egraph-sparql-vX.Y.Z`.

## 0.1.0

- A `graph/0.1` document as RDF (the `egraph:` vocabulary) in Oxigraph 0.5.14 (embedded), QLever (image, source
  revision `865503d`) and Apache Jena Fuseki 6.3.0, read back exactly; flat or typed, typed ingests scoped to one named
  graph each.
- Standards: SPARQL 1.1 Query and Update, Graph Store HTTP Protocol, RDF 1.1 N-Triples and N-Quads; RDF-star unused.
- Client-driven BFS (SPARQL has no graph algorithms) and the property-path reach check.
- `egraph-sparql-arm` (`bench/1`) and `egraph-ontology`, an OWL/RDFS ontology as a `graph/0.1` and its `view/0.1`.
- `compat.toml` and its gate (`tests/compat.rs`): image names, client and engine crate versions, contract and live tests
  held equal to the code.
- Own version, apart from the core's.
- The engines' own bulk paths (`egraph-sparql-import`): Oxigraph's bulk loader over N-Quads, Fuseki `tdb.tdbloader`
  (TDB1, offline, refuses a non-empty directory); QLever's index build is its only path.
