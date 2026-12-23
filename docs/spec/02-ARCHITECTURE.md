# Architecture

## The three layers

```
        +-----------------------------------------------+
        |  RENDERER (JavaScript, three.js)              |   only draws
        |  3D layout, particles, shaders, interaction   |
        +-----------------------^-----------------------+
                                | projection.json
        +-----------------------+-----------------------+
        |  CORE (Rust)                                  |   shared by all domains
        |  validation, cycles, layers, trunk, branches, |
        |  totals, cut, projection                      |
        +-----------------------^-----------------------+
                                | graph.json + view.json
        +-----------------------+-----------------------+
        |  ENGINE (Rust)                                |   one crate per domain
        |  domains, adapters, models, views; rules next |
        +-----------------------------------------------+
```

The core and the renderer were built first, against `graph.json` converted from Archify's data. The engine layer now exists for one domain, code (`10-ENGINE.md`); the converters remain as the parity reference.

## What each piece does

### Core

- Reads and validates a graph and a view.
- Applies the cut: decides which containers are visible under the limits.
- Aggregates relations at the level of the visible containers.
- Applies the strategy: detects cycles, computes layers, picks the trunk, grows the branches and separates the threads.
- Computes per-container totals: how many units and elements lie below, accumulated size and worst signal.
- Emits the projection.

Does not: read a domain's files, compute coordinates, decide colours.

### Renderer

- Reads a projection.
- Computes the 3D position of each container, unit and element from the structure.
- Generates the particles and draws them.
- Handles camera, selection, labels, side panel and filters.
- Requests a new projection from the core (compiled to WebAssembly) when the user opens or closes a container.

Does not: detect cycles, compute layers, pick the trunk, decide which branch hangs from which.

## Boundaries

| Boundary | Format | Producer | Consumer |
| --- | --- | --- | --- |
| Core input | `graph.json` + `view.json` | A domain engine (`egraph scan`); the Archify converter for parity | Core |
| Core output | `projection.json` | Core | Renderer |

Boundary rules:

- The core is a pure library: it takes in-memory structures and returns in-memory structures. File reading and writing live only in the command-line executable.
- The renderer imports nothing from the core except, from phase 5 on, the WebAssembly package, and uses it through a single function that returns a projection.
- The projection uses integer indices for internal references. The graph's text identifiers are kept in an `id` field so the origin can be traced back.

## Ready for bindings

The core will later be used from Python (PyO3) and from the browser (WebAssembly). To keep that door open:

- Public types serialisable with `serde`, with no complicated lifetimes or generics in the public interface.
- No threads, no clock, no network or disk access inside the library.
- Errors as custom types with a stable code and a message, not `panic`.
- One main projection function of this shape (names are indicative):

```rust
pub fn project(graph: &Graph, view: &View, cut: &Cut) -> Result<Projection, Error>;
```

No Python bindings crate exists until its phase.

## Repository structure

```
egraph/
  Cargo.toml                 workspace
  crates/
    core/                    kernel: model, validation, strategies, projection
    cli/                     cli (binary egraph): validate, project, scan
    wasm/                    wasm: WebAssembly wrapper
    drivers/<engine>/        one crate per store (cypher, sparql); drivers/port: port, the identifier rule they share
    engine/                  engine: the generic mechanism a domain runs through (walk, parse, emit)
    domains/<domain>/        one crate per domain: facts, adapters/, model, rules/, view, bank, engine
      code/                  code: source code; one adapter per language under adapters/
  renderer/                  JavaScript package @edamlabs/egraph-renderer
    src/
      layout/                3D positions from the projection
      particles/             generation of the particle buffers
      render/                scene, materials, shaders
      interaction/           camera, selection, labels, panel, search, filters, label budget
      collapse/              fold and unfold: the cut, re-projected through the wasm core
      themes/                themes; Archify's as the default theme
      i18n/                  interface string dictionaries
    demo/                    demo page that loads a projection
    tests/                   renderer tests (vitest)
  tests/                     unit tests live inside their module (src/<path>/tests.rs); integration and bench tests live here
    resources/
      contracts/             minimal example of each contract
      domains/code/          the code domain's data: archify/<dataset>/ (Archify sample data converted to graph.json),
                             convert/ (archify.mjs: converter from Archify data to graph.json), repos.json (the registry
                             of real repositories), repos/ (pinned checkouts, git-ignored; make fetch), fetch.mjs (their one owner)
      domains/filesystem/    the filesystem domain's fixed multi-level tree
      synth/                 generator of large synthetic graphs
    acceptance/              Playwright cases
      support/               indicators, bars and the Playwright reporter
      oracle/                Archify's original computation, for comparison
      repos/                 regression, parity and the Archify rules against the registry's checkouts
    integration/             the workspace's integration tests: one test binary (tests/main.rs) mirroring crates/
      tests/                 kernel · content · engine · jobs · sdk · cli · code · drivers/{port,cypher,sparql}; support/ holds the toy domain and the egraph binary builder
      drivers/               up.sh and down.sh: the Cypher servers as containers
    bench/                   the Python bench harness (ebench)
  docs/
    spec/                    this specification
    schemas/                 JSON Schema of the three contracts
    assets/                  the e-graph wordmark
    decisions.md             decision record, one dated entry each
  THIRD_PARTY_NOTICES.md
```

The converters in `tests/resources/` are test utilities. They contain domain knowledge and therefore live outside `crates/` and `renderer/`. Where an engine exists, they stay only as the reference it is measured against.
