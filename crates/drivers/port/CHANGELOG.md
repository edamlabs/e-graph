# port changelog

This crate's own record; the repo-root `CHANGELOG.md` is the core's. Targets and compatibility: `compat.toml`.
Tags: `port-vX.Y.Z`.

## 0.1.0

- The identifier rule (`PascalCase` classes, `UPPER_SNAKE` predicates, injective or refused) and the scope every driver
  shares, kept out of the core.
- No engine and no dialect: `compat.toml` holds its version and the `graph/0.1` contract it reads.
- Own version, apart from the core's.
- `retrieve`: the request (`Retrieve`: lookup, neighbours, pattern, path, subgraph), the answer, `Hops` (1 to 3) and `Reference`, the same questions answered from a graph in process, which every driver is held to; seeded request sampling.
- `Names::of` keeps one entry per distinct label, made on first sight, instead of collecting a pair per node and edge: constant memory in the graph's size (a 17-million-edge graph held about 1.5 GB for it) and one `Ident::of` per label, not per row.
- `driver::Driver`: the contract every driver meets, `ingest(&mut self, &Graph)` and `retrieve(&self, &Retrieve) -> Answer`, async (`Send` futures) with an associated `Error`. The crate root is split into `mode`, `names`, `scope`, `driver` and `retrieve`: paths are now `port::scope::Scope`, `port::names::{Ident, Names, NamingError, Kind}`, `port::mode::Mode`.
