<p align="center">
  <img src="docs/assets/e-graph.svg" alt="e-graph" height="110" />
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

The first domain is source code. On every repository where Archify can serve as a reference, the scan gives the same
modules, files, function measures and import edges, in a fraction of Archify's time (`make repos`, on a shared machine):

| Language | Parser | Repository | Agreement with Archify | Archify | e-graph |
| --- | --- | --- | --- | --- | --- |
| Python | `ruff_python_parser` | Django | 1.000 | 35.5 s | 0.20 s |
| Rust | `syn` | e-law | 1.000 | 8.4 s | 0.04 s |
| JavaScript, TypeScript | `oxc` | hono | 1.000 | 9.6 s | 0.02 s |
| Go | `tree-sitter-go` | gin | 1.000 | 2.9 s | 0.10 s |
| Java | `tree-sitter-java` | gson | 1.000 | 22.0 s | 0.10 s |
| C | `tree-sitter-c` | redis | no reference | — | 0.52 s |
| C++ | `tree-sitter-cpp` | nlohmann/json | no reference | — | 0.76 s |

```sh
egraph scan <repo> --language py --out out/      # graph.json + view.json (--depth N: container levels drawn, 1 = modules)
egraph scan pizza.owl --domain ontology --out out/   # a file is a tree of that file alone, in every domain
egraph project --graph out/graph.json --view out/view.json --out out/projection.json
egraph scan <repo> --out out/ --annotators annotators.toml   # plug annotators in (any language, over stdio); heavy ones run as jobs
```

| Path | What |
| --- | --- |
| `crates/kernel` | `kernel`: the graph model, its algorithms (`algo/` by category) and the projection |
| `crates/content` | `content`: the literal text a node stands for, resolved lazily |
| `crates/engine` | `engine`: the mechanism every domain runs through |
| `crates/jobs` | `jobs`: annotator jobs with ids, a store and a worker; `egraph jobs …` |
| `crates/sdk` | `sdk`: typed annotators plugged into the engine's door |
| `crates/domains/code` | `code`: the code domain and its language adapters |
| `crates/drivers/port` | `port`: the contract every driver meets — ingest and retrieve, scope, names |
| `crates/drivers/cypher` | `cypher`: Neo4j, Memgraph, Ladybug |
| `crates/drivers/sparql` | `sparql`: Oxigraph, QLever, Jena Fuseki |
| `crates/cli` | `egraph scan`, `egraph project`, `egraph validate`, `egraph annotate`, `egraph relabel`, `egraph jobs` |
| `crates/wasm` | the kernel in WebAssembly, for the renderer's fold and unfold |
| `renderer/` | `@edamlabs/egraph-renderer` |
| `sdk/python` | the Python SDK |
| `tests/` | `integration/` the integration crate and the driver servers; `acceptance/` Playwright cases and Archify's code as the parity oracle; `bench/` the harness and `arms/`, every engine's algorithms by category; `resources/` fixtures, generators and the repository registry |
| `docs/schemas/` | JSON Schema of the five contracts |
| `docs/spec/` | The specification; `10-ENGINE.md` for the engine |

```sh
make install      # toolchain, cargo-deny, npm packages, git hooks
make check        # lint · test · deny · law — what CI runs
make fetch        # download the pinned repositories of tests/resources/domains/code/repos.json
make parity       # each language adapter against its repository and Archify's graph of it
make viewer       # scan, project and draw real repositories in the viewer (Playwright)
make integration  # the integration crate (cross-crate, process, disk); make affected for a change's own tests
```

MIT. Third-party notices: `THIRD_PARTY_NOTICES.md`.
