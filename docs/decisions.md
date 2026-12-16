# Decisions

## 2026-12-16 — Names, licence, language

- **Context.** The spec carried provisional values (`grafo`, licence open, Spanish docs, one file per decision).
- **Decision.** Project `egraph`. Crates live in `crates/core`, `crates/cli`, `crates/wasm`, with package names
  `egraph-core`, `egraph-cli` (binary `egraph`) and `egraph-wasm`. Renderer: `@edamlabs/egraph-renderer`. Licence MIT.
  Everything in English. Decisions live in this file.
- **Evidence.** A package cannot be named `core`, because it shadows Rust's built-in `core` crate. crates.io already
  has `egraph` 0.3.0 and `egraph-core` 6.0.0-rc.5 (egraph-rs), so every crate is `publish = false` until a public name
  is chosen.
- **Rejected.** `grafo-*`. Directories carrying the prefix (`crates/egraph-core`): the path already says it.

## 2026-12-16 — The oracle runs Archify's own code; particle buffers are not committed

- **Context.** Phases 2 and 3 measure parity against Archify. A port of its algorithm could not serve as the
  reference, because it might carry the same mistakes as the core under test.
- **Decision.** `tools/oracle` vendors `atlas3d.js` byte for byte, with a pinned hash. It slices the file between two
  of its own lines and runs the slice in `node:vm` against a three.js r128 shim, which was checked against the r128
  sources. Only the structure (`oracle.json`) and a particle digest (`digest.json`) are committed. The full buffers
  are regenerated on demand.
- **Evidence.** The datasets yield 6.5k to 31.8k particles, each with 12 numbers: tens of MB of JSON per commit. The
  vendored oracle is deterministic, and a test proves it: two runs give the same bytes, and a fresh run matches the
  committed files.
- **Rejected.** Rewriting the block (the spec forbids it). Committing the buffers (weight with no signal). A headless
  browser (more moving parts for the same numbers).

## 2026-12-16 — Archify converter: a container's name is the module path

- **Context.** Parity traps P2 and P3 (`docs/archify-reference.md`). Archify indexes modules by `path`, then `id`.
  The projection orders containers by `path` (ancestor names joined), then `id`.
- **Decision.** A converted module is a root container whose `name` is Archify's module path. Its short label goes
  to `props.label`, which the core ignores. Function ids are `function:<6-digit Atlas index>`, so their final `id`
  tie-break keeps Archify's order. A function belongs to exactly one signal, the one its `fn[6]` points to: Archify
  colours a function by that index alone.
- **Evidence.** The container order then equals Archify's module order on all five datasets, checked by the parity
  test in phase 2. P4 is void: Atlas `fanIn` and `fanOut` equal the distinct-neighbour counts on every dataset.
- **Rejected.** `name` = short label: `explainer/vendor` → `vendor` reorders the containers and breaks every
  index tie-break.

## 2026-12-16 — Branch-growth tie-break: the edge whose first unit link comes first

- **Context.** Parity trap P1. When two candidate branches tie on weight, target `reach`, name and container, the
  spec breaks the tie with the smaller target index. Archify keeps the target seen first in its Map insertion
  order: the order in which each module pair first appears in `edges`.
- **Decision.** Before the target index, a tie goes to the container edge whose first unit link `(from unit, to
  unit)` comes first in contract order. `buildAtlas` sorts file edges by `(from, to)` file index
  (`overlay/atlas.mjs:192-196`), and units follow file order, so this is exactly Archify's first-seen pair. It does
  not depend on input order.
- **Evidence.** `aivo`: `aivo_agents/api` ties at weight 66 and reach 11 between `logic` (index 5) and `models`
  (index 7). Archify picks `models`, the spec's rule picks `logic`. With the new tie-break, all five datasets match
  the oracle on every container. The shuffle property test (256 random graphs) still holds.
- **Rejected.** Raw input edge order: it breaks shuffle invariance. Keeping the spec's rule: it gives up parity on a
  real dataset.
