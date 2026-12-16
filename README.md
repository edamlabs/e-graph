# e-graph

A generic graph core in Rust and a 3D particle renderer in JavaScript, decoupled by three JSON contracts:
`graph.json` + `view.json` → **core** → `projection.json` → **renderer**.

The core validates a graph, applies a cut, lifts relations, and runs a pluggable strategy (`dependency-layers`:
Tarjan cycles, condensation layers, trunk, branch growth; `containment`). The result is a projection with no
coordinates. The renderer draws it as a particle tree, with the look of the Atlas 3D view of
[Archify](https://github.com/tt-a1i/archify). Neither piece knows about any domain.

| Path | What |
| --- | --- |
| `crates/core` | `egraph-core`: the pure library |
| `crates/cli` | `egraph validate`, `egraph project` |
| `renderer/` | `@edamlabs/egraph-renderer` |
| `schemas/` | JSON Schema of the three contracts |
| `tools/oracle` | Archify's original code, run as the parity reference |
| `tests/resources/` | Contract examples and datasets |
| `docs/spec/` | The specification, phases 0–5 |

```sh
make install   # toolchain, cargo-deny, npm packages, git hooks
make check     # lint · test · deny · law — what CI runs
```

MIT. Third-party notices: `THIRD_PARTY_NOTICES.md`.
