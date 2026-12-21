# cypher changelog

This crate's own record; the repo-root `CHANGELOG.md` is the core's. Targets and compatibility: `compat.toml`.
Tags: `cypher-vX.Y.Z`.

## 0.1.0

- A `graph/0.1` document loaded into Neo4j Community (GDS 2026.11.0, `neo4j:2026.11.0-community`), Memgraph + MAGE
  (`3.15.0`) and Ladybug (`lbug` 0.23.1, embedded), read back unchanged, flat (the bench's form) or typed (real labels
  and relationship types through `port`, scoped per ingest).
- No algorithm: the drivers ingest and retrieve; each engine's native algorithms (bfs, sssp, wcc, scc, pagerank, cdlp,
  louvain, layers, lcc) are statements of `tests/bench/arms`, which reads them through the `raw` door (`Provider::rows`).
- Dialects: openCypher 9 and Neo4j Cypher 5 by default; GQL (ISO/IEC 39075:2024 subset: `FOR`, `INSERT`) on Neo4j
  through `CYPHER 25`.
- The server version probe refuses an unpinned prefix. `cypher-arm`, the `bench/1` arm, is `tests/bench/arms`'.
- `compat.toml` and its gate (`tests/compat.rs`): pins, client versions, images and live tests held equal to the code.
- Own version, apart from the core's.
- The engine's own bulk path beside the load (`cypher-import`): Neo4j `neo4j-admin database import full` (offline,
  refuses a non-empty target), Memgraph `LOAD CSV` in analytical mode (online, scoped; refuses line breaks in values),
  Ladybug `COPY FROM` (already its path). SNB SF1: Neo4j 406 → 38 s, Memgraph 341 → 99 s.
- Ladybug's prebuilt library pinned to the locked `lbug` (`LBUG_VERSION` in `.cargo/config.toml`, held by the compat gate):
  unpinned, the crate downloads the latest release, and 0.24.0 broke the version probe in CI.
- Retrieval over a typed, scoped ingest (`Provider::retrieve`): lookup, neighbours, a labelled pattern with a name filter, a shortest path and a subgraph of up to 3 hops, each a typed request and answer, held equal to the in-process oracle on the fixture and SNB SF0.1; native path on every engine (GQL form on Neo4j), the subgraph client-driven; `cypher-retrieve`. `Provider::query` leaves the public API (feature `raw`, on for the crate's own tests).
- The Bolt load streams: each batch of 10,000 parameter rows is made from the graph when it is sent, a typed group is a list of positions (`Mapping::cut`), not a copy of its rows; the client holds one batch beside the graph. Peak client memory is in the ingest result (`client`).
- `provider::Provider` meets `port::driver::Driver` (`ingest` is `load`). `src/` grouped by role: `engine/` (`neo4j`, `memgraph`, `ladybug`, `bolt`), `ingest/` (`flat`, `csv`, `counts`, `native` with its `docker`), `retrieve/`, `bank/`; paths changed accordingly (`cypher::engine::neo4j::Neo4jDriver`, `cypher::ingest::flat::canon`, `cypher::ingest::native::docker::Container`).
- `Provider::open_at` takes an optional `Login` (`model::Login`): a server opened as its own user, the test login when absent; `Neo4jDriver::connect_at` and `MemgraphDriver::connect_at` likewise. The Python binding (`crates/bindings/python`) opens servers through it.
