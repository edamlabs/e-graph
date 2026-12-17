<p align="center">
  <img src="assets/e-graph.svg" alt="e-graph" height="110" />
</p>

**Graph algorithms on any domain, drawn as a 3D particle tree.** A domain engine in Rust reads sources into a graph, a
generic core computes its structure, and a three.js renderer draws it — three pieces joined by JSON contracts:

```
sources → engine (domain) → graph.json + view.json → core → projection.json → renderer
```

The **engine** walks a tree once, parses in parallel with each language's own parser, and emits the domain's graph and
view. The **core** validates, cuts and lifts the graph and runs a pluggable strategy (`dependency-layers`: Tarjan
cycles, condensation layers, trunk, branch growth; `containment`). The **renderer** draws the projection with the look
of the Atlas 3D view of [Archify](https://github.com/tt-a1i/archify). Only the engine knows the domain.

The first domain is source code, at parity with Archify's analysis and far faster: Django is scanned in about 0.1 s
against Archify's 15–27 s, with the same modules, files, function measures and import edges.

| Language | Parser | Measured against Archify on |
| --- | --- | --- |
| Python | `ruff_python_parser` | Django — 1.000 |
| Go | `tree-sitter-go` | gin — 1.000 |

```sh
egraph scan <repo> --language py --out out/      # graph.json + view.json
egraph project --graph out/graph.json --view out/view.json --out out/projection.json
```

| Path | What |
| --- | --- |
| `crates/core` | `egraph-core`: the graph algorithms and the projection |
| `crates/engine` | `egraph-engine`: the mechanism every domain runs through |
| `crates/domains/code` | `egraph-code`: the code domain and its language adapters |
| `crates/cli` | `egraph scan`, `egraph project`, `egraph validate` |
| `crates/wasm` | the core in WebAssembly, for the renderer's fold and unfold |
| `renderer/` | `@edamlabs/egraph-renderer` |
| `schemas/` | JSON Schema of the three contracts |
| `tools/` | Archify's code as the parity oracle, its data converter, the repository registry |
| `docs/spec/` | The specification; `10-ENGINE.md` for the engine |

```sh
make install      # toolchain, cargo-deny, npm packages, git hooks
make check        # lint · test · deny · law — what CI runs
make fetch        # download the pinned repositories of tests/integration/repos.json
make parity       # each language adapter against its repository and Archify's graph of it
make integration  # scan, project and draw real repositories in the viewer (Playwright)
```

MIT. Third-party notices: `THIRD_PARTY_NOTICES.md`.
