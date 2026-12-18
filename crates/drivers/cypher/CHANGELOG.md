# egraph-cypher changelog

This crate's own record; the repo-root `CHANGELOG.md` is the core's. Targets and compatibility: `compat.toml`.
Tags: `egraph-cypher-vX.Y.Z`.

## 0.1.0

- A `graph/0.1` document loaded into Neo4j Community (GDS 2026.11.0, `neo4j:2026.11.0-community`), Memgraph + MAGE
  (`3.15.0`) and Ladybug (`lbug` 0.23.1, embedded), read back unchanged, flat (the bench's form) or typed (real labels
  and relationship types through `egraph-naming`, scoped per ingest).
- Native algorithms returning `vertex -> value`: bfs, sssp, wcc, scc, pagerank, cdlp, louvain, layers, lcc, per engine
  (see `compat.toml`); an absent one is `unsupported`, never emulated.
- Dialects: openCypher 9 and Neo4j Cypher 5 by default; GQL (ISO/IEC 39075:2024 subset: `FOR`, `INSERT`) on Neo4j
  through `CYPHER 25`.
- `egraph-cypher-arm`, the `bench/1` arm; the server version probe refuses an unpinned prefix.
- `compat.toml` and its gate (`tests/compat.rs`): pins, client versions, images and live tests held equal to the code.
- Own version, apart from the core's.
